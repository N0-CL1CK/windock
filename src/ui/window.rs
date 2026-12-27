//! Janelas que hospedam uma `View`.

use super::{
    Input, Requests, Ui,
    widgets::{TITLE_BAR, TITLE_BUTTONS, TitleButton},
};
use crate::{
    platform::appearance,
    render::{self, Surface},
};
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::atomic::{AtomicBool, AtomicIsize, Ordering},
};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::{CreateRectRgn, ScreenToClient, SetWindowRgn, ValidateRect},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use windows::core::{HSTRING, Result, w};

const MSG_WAKE: u32 = WM_APP + 20;
const MSG_CLOSE: u32 = WM_APP + 21;
const TIMER_WAKE: usize = 1;
/// Tipo da janela, guardado nela mesma. 0 enquanto ela está sendo criada.
/// A barra e a ilha: não recebem o foco.
const ROLE_BAR: isize = 1;
const ROLE_POPOVER: isize = 2;
const ROLE_WINDOW: isize = 3;
/// Vezes que o conteúdo pode mudar de altura em um mesmo quadro.
const MAX_PASSES: usize = 4;

pub trait View {
    fn ui(&mut self, ui: &mut Ui<'_>);

    /// A janela foi fechada.
    fn closed(&mut self, _hwnd: HWND) {}
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Nunca recebe o foco.
    Bar,
    /// Sobre a barra: transparente, nunca recebe o foco e só responde na área de `Ui::set_region`.
    Overlay,
    /// Recebe o foco e fecha ao perdê-lo ou com Esc.
    Popover,
    /// Janela comum, com título e botões próprios. Só fecha a pedido.
    Window(&'static str),
}

struct Host {
    kind: Kind,
    view: Box<dyn View>,
    surface: Option<Surface>,
    rect: RECT,
    scale: f32,
    input: Input,
    tracking: bool,
    /// Área já aplicada, em pixels.
    region: RECT,
    /// Quem tinha o foco antes de a janela abrir.
    previous: HWND,
}

#[derive(Default)]
struct Slot {
    /// Vazio enquanto a janela está sendo desenhada, para que a `View` possa abrir outras.
    host: Option<Box<Host>>,
    dirty: bool,
}

thread_local! {
    static HOSTS: RefCell<HashMap<isize, Slot>> = RefCell::default();
}

/// Janela que recebe os avisos dos serviços e o indicador de aviso já enviado.
static WAKE_TARGET: AtomicIsize = AtomicIsize::new(0);
static WAKE_SENT: AtomicBool = AtomicBool::new(false);

/// Redesenha todas as janelas. Pode ser chamada de qualquer thread.
pub fn post_wake() {
    let target = WAKE_TARGET.load(Ordering::Relaxed);
    if target != 0 && !WAKE_SENT.swap(true, Ordering::Relaxed) {
        let _ = unsafe { PostMessageW(Some(HWND(target as _)), MSG_WAKE, WPARAM(0), LPARAM(0)) };
    }
}

/// Redesenha todas as janelas. Só na thread da interface.
pub fn wake() {
    HOSTS.with_borrow_mut(|hosts| hosts.values_mut().for_each(|slot| slot.dirty = true));
}

fn with_host<T>(hwnd: HWND, action: impl FnOnce(&mut Host) -> T) -> Option<T> {
    HOSTS.with(|hosts| {
        let mut hosts = hosts.try_borrow_mut().ok()?;
        let slot = hosts.get_mut(&(hwnd.0 as isize))?;
        slot.dirty = true;
        slot.host.as_deref_mut().map(action)
    })
}

/// Cria a janela escondida. A primeira criada recebe os avisos dos serviços.
pub fn create(kind: Kind, view: Box<dyn View>) -> Result<HWND> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("MacosGuiPanel");
        // Registrar de novo a mesma classe falha sem consequências.
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class,
            ..Default::default()
        });
        let floating = WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        let (extra, style, title) = match kind {
            Kind::Bar => (floating | WS_EX_NOACTIVATE, WS_POPUP, "Bar"),
            Kind::Overlay => (floating | WS_EX_NOACTIVATE, WS_POPUP, "Overlay"),
            Kind::Popover => (floating, WS_POPUP, "Popover"),
            Kind::Window(title) => (WS_EX_APPWINDOW, WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX, title),
        };
        let extra = extra | WS_EX_NOREDIRECTIONBITMAP;
        let title = HSTRING::from(title);
        let hwnd =
            CreateWindowExW(extra, class, &title, style, 0, 0, 1, 1, None, None, Some(instance), None)?;
        // Fora do `Host`, que não está disponível durante o desenho.
        let role = match kind {
            Kind::Bar | Kind::Overlay => ROLE_BAR,
            Kind::Popover => ROLE_POPOVER,
            Kind::Window(_) => ROLE_WINDOW,
        };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, role);
        let host = Host {
            kind,
            view,
            surface: None,
            rect: RECT { right: 1, bottom: 1, ..Default::default() },
            scale: 1.0,
            input: Input::default(),
            tracking: false,
            region: RECT::default(),
            previous: HWND::default(),
        };
        let slot = Slot { host: Some(Box::new(host)), dirty: false };
        HOSTS.with_borrow_mut(|hosts| hosts.insert(hwnd.0 as isize, slot));
        let _ = WAKE_TARGET.compare_exchange(0, hwnd.0 as isize, Ordering::Relaxed, Ordering::Relaxed);
        Ok(hwnd)
    }
}

/// Posiciona a janela, em pixels da tela.
pub fn set_bounds(hwnd: HWND, rect: RECT, scale: f32) {
    let changed = with_host(hwnd, |host| {
        let changed = host.rect != rect;
        if changed || host.scale != scale {
            host.surface = None;
        }
        (host.rect, host.scale) = (rect, scale);
        changed
    });
    // O Windows move por conta própria as janelas de um monitor desligado.
    let mut actual = RECT::default();
    let moved = unsafe { GetWindowRect(hwnd, &mut actual) }.is_ok() && actual != rect;
    if changed == Some(true) || moved {
        place(hwnd, rect);
    }
}

fn place(hwnd: HWND, rect: RECT) {
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    let flags = SWP_NOACTIVATE | SWP_NOZORDER;
    let _ = unsafe { SetWindowPos(hwnd, None, rect.left, rect.top, width, height, flags) };
}

pub fn show(hwnd: HWND, visible: bool) {
    if visible {
        draw(hwnd);
    }
    let _ = unsafe { ShowWindow(hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
}

/// Fecha a janela depois das mensagens atuais. Seguro dentro de `View::ui`.
fn close(hwnd: HWND) {
    close_to(hwnd, HWND::default());
}

/// Fecha e, se a janela ainda tiver o foco, passa-o para `next` em vez de devolvê-lo a quem o tinha.
pub fn close_to(hwnd: HWND, next: HWND) {
    let _ = unsafe { PostMessageW(Some(hwnd), MSG_CLOSE, WPARAM(0), LPARAM(next.0 as isize)) };
}

/// Dá o foco à janela e guarda quem o tinha, para devolver ao fechar.
pub fn activate(hwnd: HWND) {
    let mut previous = unsafe { GetForegroundWindow() };
    // Trocando um painel por outro, quem conta é a janela de antes do primeiro.
    if let Some(earlier) = with_host(previous, |host| host.previous) {
        previous = earlier;
    }
    with_host(hwnd, |host| host.previous = previous);
    let _ = unsafe { SetForegroundWindow(hwnd) };
}

/// Fecha todas as janelas, no encerramento do programa.
pub fn shutdown() {
    WAKE_TARGET.store(0, Ordering::Relaxed);
    let hosts = HOSTS.take();
    for &hwnd in hosts.keys() {
        let _ = unsafe { DestroyWindow(HWND(hwnd as _)) };
    }
}

pub fn needs_frame() -> bool {
    HOSTS.with_borrow(|hosts| hosts.iter().any(|(&hwnd, slot)| slot.dirty && is_visible(hwnd)))
}

fn is_visible(hwnd: isize) -> bool {
    unsafe { IsWindowVisible(HWND(hwnd as _)) }.as_bool()
}

/// Desenha as janelas que mudaram.
pub fn frame() {
    let dirty: Vec<isize> = HOSTS
        .with_borrow(|hosts| hosts.iter().filter(|(_, slot)| slot.dirty).map(|(&hwnd, _)| hwnd).collect());
    for hwnd in dirty.into_iter().filter(|&hwnd| is_visible(hwnd)) {
        draw(HWND(hwnd as _));
    }
}

fn draw(hwnd: HWND) {
    let key = hwnd.0 as isize;
    let taken = HOSTS.with_borrow_mut(|hosts| {
        let slot = hosts.get_mut(&key)?;
        slot.dirty = false;
        slot.host.take()
    });
    let Some(mut host) = taken else { return };
    let animate = host.draw(hwnd).unwrap_or_else(|error| {
        eprintln!("janela não desenhada: {error}");
        // A superfície é refeita na próxima tentativa.
        host.surface = None;
        unsafe { SetTimer(Some(hwnd), TIMER_WAKE, 500, None) };
        false
    });
    HOSTS.with_borrow_mut(|hosts| {
        // A janela pode ter sido fechada durante o desenho.
        if let Some(slot) = hosts.get_mut(&key) {
            slot.dirty |= animate;
            slot.host = Some(host);
        }
    });
}

impl Host {
    /// Informa se a animação continua.
    fn draw(&mut self, hwnd: HWND) -> Result<bool> {
        let dark = appearance::state().dark;
        let mut requests = Requests::default();
        let mut button = None;
        for _ in 0..MAX_PASSES {
            let (width, height) = (self.rect.right - self.rect.left, self.rect.bottom - self.rect.top);
            // Uma janela só aceita uma composição por vez: solte a antiga antes.
            self.surface.take_if(|surface| !surface.is_current());
            if self.surface.is_none() {
                self.surface = Some(Surface::new(hwnd, width as u32, height as u32)?);
            }
            let Some(surface) = &self.surface else { return Ok(false) };
            let size = (width as f32 / self.scale, height as f32 / self.scale);
            let had_events = self.input.has_events();
            surface.draw(|surface| {
                let mut ui = Ui::new(surface, size, self.scale, self.input, dark);
                if !matches!(self.kind, Kind::Bar | Kind::Overlay) {
                    let panel = super::Rect::new(0.0, 0.0, size.0, size.1);
                    ui.fill(panel, 12.0, ui.theme.panel);
                    ui.stroke(panel.inset(0.5), 11.5, 1.0, ui.theme.border);
                }
                if let Kind::Window(title) = self.kind {
                    button = ui.title_bar(title).or(button);
                }
                self.view.ui(&mut ui);
                requests = ui.requests;
            })?;
            self.input.settle();
            let height = requests.height.map(|height| (height * self.scale).ceil() as i32);
            if let Some(height) = height.filter(|&height| height != self.rect.bottom - self.rect.top) {
                self.rect.bottom = self.rect.top + height.max(1);
                self.surface = None;
                place(hwnd, self.rect);
            } else if !had_events {
                // Depois de um clique, desenha de novo para mostrar o estado que ele mudou.
                break;
            }
        }
        if let Some(region) = requests.region {
            self.set_region(hwnd, region);
        }
        match button {
            Some(TitleButton::Close) => close(hwnd),
            Some(TitleButton::Minimize) => drop(unsafe { ShowWindowAsync(hwnd, SW_MINIMIZE) }),
            None => {}
        }
        unsafe {
            match requests.wake_in {
                Some(delay) => drop(SetTimer(Some(hwnd), TIMER_WAKE, delay.as_millis() as u32, None)),
                None => drop(KillTimer(Some(hwnd), TIMER_WAKE)),
            }
        }
        if let Some(surface) = &self.surface {
            surface.present()?;
        }
        Ok(requests.animate)
    }

    fn set_region(&mut self, hwnd: HWND, region: super::Rect) {
        // Para fora, senão a borda suavizada seria cortada.
        let region = RECT {
            left: (region.x * self.scale).floor() as i32,
            top: (region.y * self.scale).floor() as i32,
            right: (region.right() * self.scale).ceil() as i32,
            bottom: (region.bottom() * self.scale).ceil() as i32,
        };
        if region != std::mem::replace(&mut self.region, region) {
            unsafe {
                // A partir daqui a região é do Windows.
                let shape = CreateRectRgn(region.left, region.top, region.right, region.bottom);
                SetWindowRgn(hwnd, Some(shape), false);
            }
        }
    }

    fn point(&self, lparam: LPARAM) -> (f32, f32) {
        let x = (lparam.0 & 0xffff) as i16 as f32;
        let y = (lparam.0 >> 16 & 0xffff) as i16 as f32;
        (x / self.scale, y / self.scale)
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEMOVE => {
                let track = with_host(hwnd, |host| {
                    host.input.cursor = Some(host.point(lparam));
                    !std::mem::replace(&mut host.tracking, true)
                });
                if track == Some(true) {
                    let mut request = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut request);
                }
            }
            WM_MOUSELEAVE => drop(with_host(hwnd, |host| {
                host.tracking = false;
                if host.input.press.is_none() {
                    host.input.cursor = None;
                }
            })),
            WM_LBUTTONDOWN => {
                with_host(hwnd, |host| {
                    host.input.cursor = Some(host.point(lparam));
                    host.input.press = host.input.cursor;
                });
                SetCapture(hwnd);
            }
            WM_LBUTTONUP => {
                with_host(hwnd, |host| {
                    host.input.cursor = Some(host.point(lparam));
                    host.input.released = true;
                });
                let _ = ReleaseCapture();
            }
            WM_CAPTURECHANGED => drop(with_host(hwnd, |host| {
                if !host.input.released {
                    host.input.press = None;
                }
            })),
            WM_RBUTTONUP => drop(with_host(hwnd, |host| {
                host.input.cursor = Some(host.point(lparam));
                host.input.right_released = true;
            })),
            WM_MOUSEWHEEL => {
                let mut point = screen_point(lparam);
                let _ = ScreenToClient(hwnd, &mut point);
                with_host(hwnd, |host| {
                    host.input.cursor = Some((point.x as f32 / host.scale, point.y as f32 / host.scale));
                    host.input.wheel += (wparam.0 >> 16) as i16 as f32 / WHEEL_DELTA as f32;
                });
            }
            WM_MOUSEACTIVATE if role(hwnd) == ROLE_BAR => return LRESULT(MA_NOACTIVATE as isize),
            WM_ACTIVATE if wparam.0 & 0xffff == 0 && role(hwnd) == ROLE_POPOVER => close(hwnd),
            WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize && role(hwnd) == ROLE_POPOVER => close(hwnd),
            WM_CLOSE if role(hwnd) == ROLE_WINDOW => close(hwnd),
            // No processo da dock, quem cuida disso é ela.
            WM_DWMCOMPOSITIONCHANGED if role(hwnd) == ROLE_WINDOW => {
                render::reset();
                wake();
            }
            WM_NCHITTEST if role(hwnd) == ROLE_WINDOW => {
                let mut point = screen_point(lparam);
                let _ = ScreenToClient(hwnd, &mut point);
                let scale = with_host(hwnd, |host| host.scale).unwrap_or(1.0);
                let (x, y) = (point.x as f32 / scale, point.y as f32 / scale);
                let title = y < TITLE_BAR && x >= TITLE_BUTTONS;
                return LRESULT(if title { HTCAPTION } else { HTCLIENT } as isize);
            }
            // Arrastada pelo usuário.
            WM_MOVE if role(hwnd) == ROLE_WINDOW && !IsIconic(hwnd).as_bool() => {
                let POINT { x, y } = screen_point(lparam);
                with_host(hwnd, |host| {
                    let (width, height) =
                        (host.rect.right - host.rect.left, host.rect.bottom - host.rect.top);
                    host.rect = RECT { left: x, top: y, right: x + width, bottom: y + height };
                });
            }
            // Passou para um monitor com outra escala.
            WM_DPICHANGED if role(hwnd) == ROLE_WINDOW => {
                let suggested = *(lparam.0 as *const RECT);
                set_bounds(hwnd, suggested, (wparam.0 & 0xffff) as f32 / 96.0);
            }
            WM_KEYDOWN => {
                // Cada quadro atende uma tecla: desenha antes se já houver outra esperando.
                if with_host(hwnd, |host| host.input.key.is_some()) == Some(true) {
                    draw(hwnd);
                }
                with_host(hwnd, |host| host.input.key = Some(wparam.0 as u16));
            }
            WM_TIMER => {
                let _ = KillTimer(Some(hwnd), TIMER_WAKE);
                with_host(hwnd, |_| ());
            }
            WM_PAINT => {
                let _ = ValidateRect(Some(hwnd), None);
            }
            // O relógio agendou o próximo desenho pela hora antiga.
            WM_TIMECHANGE => wake(),
            MSG_WAKE => {
                WAKE_SENT.store(false, Ordering::Relaxed);
                wake();
            }
            MSG_CLOSE => {
                let slot = HOSTS.with_borrow_mut(|hosts| hosts.remove(&(hwnd.0 as isize)));
                if let Some(mut host) = slot.and_then(|slot| slot.host) {
                    let next = if lparam.0 == 0 { host.previous } else { HWND(lparam.0 as _) };
                    if GetForegroundWindow() == hwnd && !next.is_invalid() {
                        let _ = SetForegroundWindow(next);
                    }
                    host.view.closed(hwnd);
                }
                let _ = DestroyWindow(hwnd);
            }
            _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
    LRESULT(0)
}

fn role(hwnd: HWND) -> isize {
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) }
}

fn screen_point(lparam: LPARAM) -> POINT {
    POINT { x: (lparam.0 & 0xffff) as i16 as i32, y: (lparam.0 >> 16 & 0xffff) as i16 as i32 }
}
