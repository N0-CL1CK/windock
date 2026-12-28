//! Janelas, mensagens e animação da dock.

mod items;
mod layout;
mod menu;
mod pins;
mod view;

use crate::{
    config::{self, Config},
    icons, lamp,
    platform::{
        appbar::{AppBar, Edge},
        appearance, events, shell, taskbar, thumbnail, toast, trash, windows as apps,
    },
    popover::{self, Panel},
    render::{self, Style, Surface},
    ui,
};
use items::{Item, Kind};
use layout::{Cursor, Layout, Metrics};
use menu::{Choice, Entry, ItemMenu, Menu, MenuView};
use std::{cell::RefCell, sync::OnceLock, time::Instant};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::WM_MOUSELEAVE,
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
        WindowsAndMessaging::*,
    },
};
use windows::core::{PCWSTR, Result, w};

const MSG_WINDOWS: u32 = WM_APP + 1;
const MSG_FOREGROUND_MOVED: u32 = WM_APP + 2;
const MSG_CONFIG: u32 = WM_APP + 3;
const MSG_APPBAR: u32 = WM_APP + 4;
const MSG_MINIMIZED: u32 = WM_APP + 5;
const MSG_ICONS: u32 = WM_APP + 6;

const TIMER_WINDOWS: usize = 1;
const TIMER_FULLSCREEN: usize = 2;
const TIMER_CONFIG: usize = 3;
const TIMER_GEOMETRY: usize = 4;
const TIMER_HIDE: usize = 5;
const TIMER_ICONS: usize = 6;
/// Um a mais que o último: é o tamanho da lista de temporizadores.
const TIMER_COUNT: usize = 7;

const LABEL_SIZE: f32 = 13.0;
/// Espaço acima do ícone para o pulo e o nome do app.
const LABEL_ROOM: f32 = 48.0;
/// Folga entre a dock e as janelas maximizadas.
const RESERVED_GAP: f32 = 4.0;
/// Quanto mover o mouse para um clique virar arraste.
const DRAG_THRESHOLD: f32 = 6.0;
/// Espera antes de esconder a dock, em milissegundos.
const HIDE_DELAY: u32 = 350;
const SLIDE_SECONDS: f32 = 0.22;
/// Faixa na borda da tela que traz a dock de volta.
const TRIGGER_PIXELS: i32 = 2;

thread_local! {
    static DOCK: RefCell<Option<Dock>> = const { RefCell::new(None) };
}

/// Onde a dock fica. Mudou, tudo é recriado.
#[derive(Clone, Copy, Default, PartialEq)]
struct Geometry {
    screen: RECT,
    /// Limite inferior: a borda da tela ou o topo da barra de tarefas.
    bottom: i32,
    dpi: u32,
}

/// Botão esquerdo pressionado sobre um item.
struct Press {
    /// Chave do item. A posição não serve: a lista pode mudar durante o clique.
    key: String,
    start: f32,
    /// Do centro do ícone até o cursor.
    grab: f32,
    dragging: bool,
}

/// O que muda a aparência da dock sem passar pelas mensagens dela.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    dark: bool,
    trash_full: bool,
}

impl Look {
    fn current() -> Self {
        Self { dark: appearance::state().dark, trash_full: trash::is_full() }
    }
}

struct Dock {
    canvas: HWND,
    input: HWND,
    /// Barra superior.
    /// Janelas que o guardião conhece: a de entrada e as barras superiores.
    guarded: Vec<HWND>,
    appbar: AppBar,
    config: Config,
    monitor: HMONITOR,
    geometry: Geometry,
    /// Área do canvas na tela.
    area: RECT,
    scale: f32,
    surface: Option<Surface>,
    items: Vec<Item>,
    /// Posição do cursor no canvas enquanto ele está sobre a dock.
    cursor: Option<f32>,
    last_cursor: f32,
    /// Intensidade da ampliação, de 0 a 1.
    hover: f32,
    press: Option<Press>,
    /// Menu aberto. Enquanto isso a ampliação fica parada sob ele.
    menu: Option<HWND>,
    /// Com ocultação automática: o cursor está ou esteve há pouco na dock.
    keep_open: bool,
    /// 0 fora da tela, 1 no lugar.
    reveal: f32,
    /// A barra do Windows está escondida por nós.
    taskbar_hidden: bool,
    /// O usuário pediu para ver a barra do Windows por enquanto.
    taskbar_requested: bool,
    /// Timers já agendados, para juntar rajadas de avisos em uma só atualização.
    scheduled: [bool; TIMER_COUNT],
    input_rect: RECT,
    hidden: bool,
    /// Como estava no último quadro.
    look: Look,
    dirty: bool,
    last_frame: Option<Instant>,
}

/// Abre a dock. As barras superiores já precisam existir.
pub fn open(config: Config) -> Result<()> {
    unsafe {
        let canvas = create_window(
            w!("MacosGuiDockCanvas"),
            canvas_proc,
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_LAYERED,
        )?;
        let input = create_window(w!("MacosGuiDockInput"), input_proc, WS_EX_LAYERED)?;
        // Alfa 0 deixaria os cliques passarem; 1 em 255 é imperceptível.
        SetLayeredWindowAttributes(input, COLORREF(0), 1, LWA_ALPHA)?;

        let mut dock = Dock {
            canvas,
            input,
            guarded: reserving(input),
            appbar: AppBar::new(input, Edge::Bottom, MSG_APPBAR),
            config,
            monitor: HMONITOR::default(),
            geometry: Geometry::default(),
            area: RECT::default(),
            scale: 1.0,
            surface: None,
            items: items::initial(),
            cursor: None,
            last_cursor: 0.0,
            hover: 0.0,
            press: None,
            menu: None,
            keep_open: false,
            reveal: 1.0,
            taskbar_hidden: false,
            taskbar_requested: false,
            scheduled: [false; TIMER_COUNT],
            input_rect: RECT::default(),
            hidden: false,
            look: Look::current(),
            dirty: true,
            last_frame: None,
        };
        dock.sync_windows();
        if let Err(error) = taskbar::start_guard(&dock.guarded) {
            eprintln!("guardião não iniciado: {error}");
        }
        dock.apply_taskbar();
        dock.rebuild()?;
        dock.frame();
        let _ = ShowWindow(canvas, SW_SHOWNOACTIVATE);
        let _ = ShowWindow(input, SW_SHOWNOACTIVATE);
        dock.update_visibility();
        icons::set_enabled(dock.config.appearance.windows_icons);
        DOCK.set(Some(dock));

        events::subscribe(events::Messages {
            target: input,
            list_changed: MSG_WINDOWS,
            foreground_moved: MSG_FOREGROUND_MOVED,
            minimized: MSG_MINIMIZED,
        });
        let target = input.0 as isize;
        for (folder, message) in [(config::folder(), MSG_CONFIG), (config::icons_folder(), MSG_ICONS)] {
            config::watch(folder, false, move || {
                let _ = PostMessageW(Some(HWND(target as _)), message, WPARAM(0), LPARAM(0));
            });
        }
        Ok(())
    }
}

pub fn close() {
    DOCK.set(None);
}

pub fn animating() -> bool {
    with_dock(|dock| dock.animating()).unwrap_or(false)
}

pub fn frame() {
    with_dock(|dock| {
        if dock.animating() {
            dock.frame();
        }
    });
}

/// Encerra o programa e devolve a barra do Windows.
pub fn quit() {
    if let Some(input) = with_dock(|dock| dock.input) {
        // Por mensagem, para ser seguro no meio de um desenho.
        let _ = unsafe { PostMessageW(Some(input), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

/// Mostra a barra do Windows por enquanto, ou volta a escondê-la.
pub fn toggle_taskbar() {
    with_dock(|dock| {
        dock.taskbar_requested = !dock.taskbar_requested;
        dock.apply_taskbar();
    });
}

/// Acessa a dock, exceto se ela já estiver em uso mais acima na pilha.
fn with_dock<T>(action: impl FnOnce(&mut Dock) -> T) -> Option<T> {
    DOCK.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(action))
}

/// As janelas que reservam espaço na tela.
fn reserving(input: HWND) -> Vec<HWND> {
    [vec![input], crate::bar::windows()].concat()
}

fn create_window(class: PCWSTR, proc: Proc, style: WINDOW_EX_STYLE) -> Result<HWND> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: class,
            ..Default::default()
        });
        let style = style | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let title = w!("Dock");
        CreateWindowExW(style, class, title, WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None)
    }
}

type Proc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

unsafe extern "system" fn canvas_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Aviso de que o Explorer reiniciou e criou uma barra de tarefas nova.
fn taskbar_created() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

unsafe extern "system" fn input_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => drop(with_dock(Dock::mouse_moved)),
        WM_MOUSELEAVE => drop(with_dock(Dock::mouse_left)),
        WM_LBUTTONDOWN => drop(with_dock(Dock::mouse_down)),
        WM_LBUTTONUP => drop(with_dock(Dock::mouse_up)),
        WM_CAPTURECHANGED => drop(with_dock(Dock::cancel_press)),
        WM_RBUTTONUP => show_menu(),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        MSG_WINDOWS => {
            with_dock(|dock| {
                if dock.taskbar_hidden {
                    taskbar::keep_hidden();
                }
                dock.schedule(TIMER_WINDOWS, 80);
            });
        }
        MSG_MINIMIZED => {
            let window = HWND(wparam.0 as _);
            // O efeito mexe em janelas: não pode segurar a dock emprestada.
            if let Some(target) = with_dock(|dock| dock.lamp_target(window)).flatten() {
                lamp::minimize(window, target);
            }
        }
        MSG_FOREGROUND_MOVED => drop(with_dock(|dock| dock.schedule(TIMER_FULLSCREEN, 200))),
        MSG_CONFIG => drop(with_dock(|dock| dock.schedule(TIMER_CONFIG, 120))),
        MSG_ICONS => drop(with_dock(|dock| dock.schedule(TIMER_ICONS, 300))),
        MSG_APPBAR | WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED => {
            with_dock(|dock| dock.schedule(TIMER_GEOMETRY, 150));
        }
        WM_TIMER => drop(with_dock(|dock| dock.timer(wparam.0))),
        WM_ENDSESSION if wparam.0 != 0 => drop(with_dock(Dock::shutdown)),
        WM_DESTROY => {
            with_dock(Dock::shutdown);
            unsafe { PostQuitMessage(0) }
        }
        WM_DWMCOMPOSITIONCHANGED => {
            lamp::close();
            render::reset();
            ui::wake();
            with_dock(|dock| dock.schedule(TIMER_GEOMETRY, 150));
        }
        _ if msg == taskbar_created() => drop(with_dock(Dock::explorer_restarted)),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

/// A janela do menu é criada sem a dock emprestada: abri-la pode mandar mensagens para cá.
fn show_menu() {
    let Some((view, rect, scale)) = with_dock(Dock::open_menu) else { return };
    let menu = popover::open(Panel::DockMenu, Box::new(view), rect, scale);
    with_dock(|dock| dock.menu = menu);
}

fn menu_chosen(choice: Choice, key: &str) {
    let Some(input) = with_dock(|dock| dock.input) else { return };
    match choice {
        // A pergunta do Windows abriria atrás das janelas se o foco voltasse para outro programa.
        Choice::EmptyTrash => popover::close_to(input),
        _ => popover::close(),
    }
    match choice {
        Choice::ToggleTaskbar => toggle_taskbar(),
        Choice::Settings => crate::settings::open(),
        Choice::Quit => quit(),
        _ => drop(with_dock(|dock| dock.run(choice, key))),
    }
}

fn menu_closed(hwnd: HWND) {
    with_dock(|dock| {
        // Outro menu pode já ter tomado o lugar deste.
        if dock.menu == Some(hwnd) {
            dock.menu = None;
            dock.dirty = true;
            dock.schedule(TIMER_HIDE, HIDE_DELAY);
            if dock.cursor.is_some() {
                dock.mouse_moved();
            }
        }
    });
}

impl Dock {
    fn metrics(&self) -> Metrics {
        let dock = &self.config.dock;
        let icon = dock.icon_size * self.scale;
        Metrics {
            icon,
            magnified: if dock.magnification { dock.magnified_size * self.scale } else { icon },
            gap: icon * 0.1,
            pad: icon * 0.16,
        }
    }

    fn margin(&self) -> f32 {
        self.config.dock.bottom_margin * self.scale
    }

    fn layout(&self, cursor: Option<Cursor>) -> Layout {
        let slots: Vec<_> = self.items.iter().map(Item::slot).collect();
        let center = (self.area.right - self.area.left) as f32 / 2.0;
        layout::compute(&slots, &self.metrics(), center, cursor)
    }

    fn current_layout(&self) -> Layout {
        let cursor = Cursor { x: self.last_cursor, strength: self.hover };
        self.layout((self.hover > 0.0).then_some(cursor))
    }

    fn hovered(&self) -> Option<usize> {
        let index = layout::hit(&self.current_layout(), self.cursor?)?;
        (self.items[index].kind != Kind::Separator).then_some(index)
    }

    fn find(&self, key: &str) -> Option<usize> {
        self.items.iter().position(|item| item.kind != Kind::Separator && item.key == key)
    }

    // --- Posição na tela ---

    fn read_geometry(&mut self) -> Result<Geometry> {
        unsafe {
            self.monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(self.monitor, &mut info).ok()?;
            let (mut dpi, mut dpi_y) = (96, 96);
            GetDpiForMonitor(self.monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y)?;
            let screen = info.rcMonitor;
            Ok(Geometry { screen, bottom: self.appbar.free_position(screen), dpi })
        }
    }

    /// Recalcula posição e tamanho e recria tudo o que depende da GPU.
    fn rebuild(&mut self) -> Result<()> {
        self.check_bars();
        self.geometry = self.read_geometry()?;
        let Geometry { screen, bottom, dpi } = self.geometry;
        self.scale = dpi as f32 / 96.0;
        let metrics = self.metrics();

        let dock = &self.config.dock;
        let reserved = if dock.reserve_space && !dock.auto_hide {
            self.margin() + metrics.icon + 2.0 * metrics.pad + RESERVED_GAP * self.scale
        } else {
            0.0
        };
        self.appbar.reserve(screen, bottom, reserved.ceil() as i32);

        let height = self.margin()
            + metrics.pad
            + metrics.magnified.max(metrics.icon)
            + metrics.icon * view::BOUNCE
            + LABEL_ROOM * self.scale;
        self.area = RECT { top: bottom - height.ceil() as i32, bottom, ..screen };
        let (width, height) = (self.area.right - self.area.left, self.area.bottom - self.area.top);
        let flags = SWP_NOACTIVATE | SWP_NOZORDER;
        unsafe { SetWindowPos(self.canvas, None, self.area.left, self.area.top, width, height, flags)? };

        // Uma janela só aceita uma composição por vez: solte a antiga antes.
        self.surface = None;
        let surface = Surface::new(self.canvas, width as u32, height as u32)?;
        for item in &mut self.items {
            item.load_graphics(&surface, LABEL_SIZE * self.scale);
        }
        self.surface = Some(surface);
        self.dirty = true;
        Ok(())
    }

    fn rebuild_or_retry(&mut self) {
        if let Err(error) = self.rebuild() {
            eprintln!("não foi possível montar a dock: {error}");
            self.schedule(TIMER_GEOMETRY, 2000);
        }
    }

    /// Só recria se algo mudou: os avisos do Windows são bem mais frequentes que as mudanças.
    fn check_geometry(&mut self) {
        self.check_bars();
        let current = self.read_geometry();
        self.surface.take_if(|surface| !surface.is_current());
        if self.surface.is_none() || current.is_ok_and(|geometry| geometry != self.geometry) {
            self.rebuild_or_retry();
        }
    }

    /// Um monitor novo traz uma barra que o guardião ainda não conhece.
    fn check_bars(&mut self) {
        crate::bar::check_geometry();
        let windows = reserving(self.input);
        if windows == self.guarded {
            return;
        }
        if let Err(error) = taskbar::start_guard(&windows) {
            eprintln!("guardião não trocado: {error}");
        }
        self.guarded = windows;
        self.apply_taskbar();
    }

    // --- Barra de tarefas ---

    fn apply_taskbar(&mut self) {
        self.taskbar_hidden = self.config.dock.replace_taskbar && !self.taskbar_requested;
        if !self.taskbar_hidden {
            taskbar::restore();
        } else if let Err(error) = taskbar::hide(&self.guarded) {
            eprintln!("barra de tarefas mantida: {error}");
            self.taskbar_hidden = false;
        }
        self.schedule(TIMER_GEOMETRY, 150);
    }

    fn explorer_restarted(&mut self) {
        self.appbar.forget();
        crate::bar::explorer_restarted();
        icons::refresh();
        self.apply_taskbar();
        self.rebuild_or_retry();
    }

    /// Devolve ao Windows tudo o que a dock ocupou.
    fn shutdown(&mut self) {
        self.appbar.release();
        crate::bar::release();
        self.taskbar_hidden = false;
        taskbar::restore();
        thumbnail::restore_transitions();
        toast::restore();
    }

    // --- Animação ---

    fn animating(&self) -> bool {
        !self.hidden && self.surface.is_some() && (self.dirty || self.look != Look::current())
    }

    fn update_look(&mut self) {
        let before = std::mem::replace(&mut self.look, Look::current());
        if before.dark != self.look.dark {
            return self.reload_icons();
        }
        if before.trash_full != self.look.trash_full
            && let Some(surface) = &self.surface
            && let Some(trash) = self.items.iter_mut().find(|item| item.kind == Kind::Trash)
        {
            trash.load_graphics(surface, LABEL_SIZE * self.scale);
        }
    }

    fn should_reveal(&self) -> bool {
        !self.config.dock.auto_hide
            || self.keep_open
            || self.menu.is_some()
            || self.press.is_some()
            || self.items.iter().any(Item::is_bouncing)
    }

    fn frame(&mut self) {
        let now = Instant::now();
        let dt = self.last_frame.map_or(1.0 / 60.0, |last| (now - last).as_secs_f32().min(0.05));

        let hover = if self.cursor.is_some() || self.menu.is_some() { 1.0 } else { 0.0 };
        self.hover += (hover - self.hover) * (1.0 - (-dt * 16.0).exp());
        if (hover - self.hover).abs() < 0.003 {
            self.hover = hover;
        }
        let moving = items::advance(&mut self.items, dt);
        let reveal = if self.should_reveal() { 1.0 } else { 0.0 };
        let step = dt / SLIDE_SECONDS;
        self.reveal += (reveal - self.reveal).clamp(-step, step);
        self.dirty = moving || self.hover != hover || self.reveal != reveal;
        self.last_frame = self.dirty.then_some(now);

        self.update_look();
        self.place_input();
        let layout = self.current_layout();
        let dragged = self.press.as_ref().filter(|press| press.dragging);
        let dragged = dragged.and_then(|p| Some((self.find(&p.key)?, self.last_cursor - p.grab)));
        let label = if self.config.dock.show_labels && dragged.is_none() && self.menu.is_none() {
            self.hovered()
        } else {
            None
        };
        let metrics = self.metrics();
        // Suaviza o começo e o fim do deslize; a sobra esconde também a sombra.
        let eased = self.reveal * self.reveal * (3.0 - 2.0 * self.reveal);
        let travel = metrics.icon + 2.0 * metrics.pad + self.margin() + 8.0 * self.scale;
        let scene = view::Scene {
            items: &self.items,
            layout: &layout,
            metrics,
            scale: self.scale,
            bottom: self.bar_bottom() + (1.0 - eased) * travel,
            canvas_width: (self.area.right - self.area.left) as f32,
            opacity: self.config.dock.opacity,
            dark: self.look.dark,
            label: label.map(|index| (index, self.hover)),
            pressed: self.press.as_ref().and_then(|press| self.find(&press.key)),
            dragged,
        };
        let Some(surface) = &self.surface else { return };
        if let Err(error) = surface.frame(|surface| view::draw(surface, &scene)) {
            eprintln!("dispositivo gráfico perdido: {error}");
            self.surface = None;
            self.schedule(TIMER_GEOMETRY, 500);
        }
    }

    fn bar_bottom(&self) -> f32 {
        (self.area.bottom - self.area.top) as f32 - self.margin()
    }

    /// Ajusta a área clicável: a barra em repouso, mais alta enquanto há ampliação.
    /// Escondida, sobra só uma faixa na borda da tela.
    fn place_input(&mut self) {
        let metrics = self.metrics();
        let rest = self.layout(None);
        let icon = if self.cursor.is_some() { metrics.magnified.max(metrics.icon) } else { metrics.icon };
        let top = if self.should_reveal() {
            self.area.top + (self.bar_bottom() - icon - 2.0 * metrics.pad) as i32
        } else {
            self.area.bottom - TRIGGER_PIXELS
        };
        let rect = RECT {
            left: self.area.left + rest.left as i32,
            top,
            right: self.area.left + rest.right as i32,
            // Até a borda da área, para não perder o cursor na margem inferior.
            bottom: self.area.bottom,
        };
        if rect != self.input_rect {
            self.input_rect = rect;
            let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
            let flags = SWP_NOACTIVATE | SWP_NOZORDER;
            let _ = unsafe { SetWindowPos(self.input, None, rect.left, rect.top, width, height, flags) };
        }
    }

    // --- Mouse ---

    fn track_leave(&self) {
        let mut request = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.input,
            dwHoverTime: 0,
        };
        let _ = unsafe { TrackMouseEvent(&mut request) };
    }

    fn mouse_moved(&mut self) {
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) }.is_err() {
            return;
        }
        if self.cursor.is_none() {
            self.track_leave();
        }
        if self.menu.is_some() {
            self.cursor = Some(self.last_cursor);
            return;
        }
        self.last_cursor = (point.x - self.area.left) as f32;
        self.cursor = Some(self.last_cursor);
        self.keep_open = true;
        self.dirty = true;
        self.drag();
    }

    fn mouse_left(&mut self) {
        // Durante o arraste o mouse pode sair da dock sem soltar o ícone.
        if self.press.is_none() {
            self.cursor = None;
            self.dirty = true;
            self.schedule(TIMER_HIDE, HIDE_DELAY);
        }
    }

    fn mouse_down(&mut self) {
        popover::close();
        // O clique fora do menu só o fecha.
        if self.menu.is_some() {
            return;
        }
        let Some(index) = self.hovered() else { return };
        self.press = Some(Press {
            key: self.items[index].key.clone(),
            start: self.last_cursor,
            grab: self.last_cursor - self.current_layout().cells[index].center(),
            dragging: false,
        });
        self.dirty = true;
        // Continua recebendo o mouse mesmo fora da dock.
        unsafe { SetCapture(self.input) };
    }

    fn mouse_up(&mut self) {
        let Some(press) = self.press.take() else { return };
        self.dirty = true;
        let mut point = POINT::default();
        let inside = unsafe {
            let _ = ReleaseCapture();
            GetCursorPos(&mut point).is_ok() && WindowFromPoint(point) == self.input
        };
        if press.dragging {
            self.drop_item(&press);
        } else if inside
            && let Some(index) = self.hovered()
            && self.items[index].key == press.key
        {
            self.activate(index);
        }
        if inside { self.track_leave() } else { self.mouse_left() }
    }

    fn cancel_press(&mut self) {
        if let Some(press) = self.press.take() {
            if press.dragging {
                self.drop_item(&press);
            }
            self.mouse_left();
        }
    }

    fn activate(&mut self, index: usize) {
        let item = &mut self.items[index];
        if !item.windows.is_empty() {
            if let Some(window) = apps::toggle(&item.windows) {
                lamp::focus(window, self.lamp_target(window));
            }
        } else {
            shell::launch(&item.target);
            if item.is_app() {
                item.start_bounce();
            }
        }
    }

    /// Move o item pressionado para o lugar sob o cursor.
    fn drag(&mut self) {
        let Some(press) = &mut self.press else { return };
        press.dragging |= (self.last_cursor - press.start).abs() > DRAG_THRESHOLD * self.scale;
        let (dragging, key) = (press.dragging, press.key.clone());
        let (Some(from), Some((first, last))) = (self.find(&key), items::movable_range(&self.items)) else {
            return;
        };
        if !(first..=last).contains(&from) {
            // Explorador e Lixeira não saem do lugar.
            if let Some(press) = &mut self.press {
                press.dragging = false;
            }
            return;
        }
        let before = self.layout(None);
        let to = before.cells[first..=last]
            .iter()
            .position(|cell| self.last_cursor < cell.left + cell.width)
            .map_or(last, |offset| first + offset);
        if !dragging || from == to {
            return;
        }
        let mut centers: Vec<f32> = before.cells.iter().map(|cell| cell.center()).collect();
        let center = centers.remove(from);
        centers.insert(to, center);
        let item = self.items.remove(from);
        self.items.insert(to, item);
        // Cada vizinho parte de onde estava e desliza até o lugar novo.
        let after = self.layout(None);
        for ((item, cell), center) in self.items.iter_mut().zip(&after.cells).zip(centers) {
            item.shift += center - cell.center();
        }
        self.items[to].shift = 0.0;
    }

    fn drop_item(&mut self, press: &Press) {
        let Some(index) = self.find(&press.key) else { return };
        let center = self.current_layout().cells[index].center();
        self.items[index].shift = self.last_cursor - press.grab - center;
        self.save_pins();
    }

    fn save_pins(&self) {
        if let Err(error) = pins::save(&self.items) {
            eprintln!("não foi possível gravar os apps fixados: {error}");
        }
    }

    // --- Menu ---

    /// Devolve o menu do item sob o cursor, onde ele fica na tela e a escala.
    fn open_menu(&mut self) -> (MenuView, RECT, f32) {
        // Com outro menu aberto, a posição do cursor estava parada.
        self.menu = None;
        self.mouse_moved();
        let hovered = self.hovered();
        self.frame();
        let layout = self.current_layout();
        let active = unsafe { GetForegroundWindow() };
        let (mut x, mut icon, mut key) = (self.last_cursor, self.metrics().icon, String::new());
        let item = hovered.map(|index| {
            let item = &self.items[index];
            (x, icon, key) = (layout.cells[index].center(), layout.cells[index].icon, item.key.clone());
            let entry = |&hwnd: &HWND| Entry { hwnd, title: apps::title(hwnd), active: hwnd == active };
            ItemMenu {
                windows: item.windows.iter().map(entry).collect(),
                pinned: (index > 0 && item.is_app()).then_some(item.kind == Kind::Pinned),
                trash_full: (item.kind == Kind::Trash).then(trash::is_full),
            }
        });
        let top = self.bar_bottom() - self.metrics().pad - icon - 6.0 * self.scale;
        let anchor = POINT { x: self.area.left + x as i32, y: self.area.top + top as i32 };
        let taskbar_visible = self.config.dock.replace_taskbar.then_some(!self.taskbar_hidden);
        let rows = menu::rows(Menu { item, taskbar_visible });

        let style = Style { size: menu::TEXT_SIZE, ..Style::default() };
        let measure =
            |text: &str| self.surface.as_ref().map_or(0.0, |s| s.measure_text(text, &style, 1000.0).0);
        let (width, height) = menu::size(&rows, measure);
        let (width, height) = ((width * self.scale) as i32, (height * self.scale).ceil() as i32);
        let (screen, edge) = (self.geometry.screen, (6.0 * self.scale) as i32);
        let left = (anchor.x - width / 2).min(screen.right - edge - width).max(screen.left + edge);
        let rect = RECT { left, top: anchor.y - height, right: left + width, bottom: anchor.y };
        (MenuView::new(rows, key), rect, self.scale)
    }

    fn run(&mut self, choice: Choice, key: &str) {
        self.dirty = true;
        let index = self.find(key);
        match (choice, index) {
            (Choice::Focus(hwnd), _) => lamp::focus(hwnd, self.lamp_target(hwnd)),
            (Choice::EmptyTrash, _) => trash::empty(),
            (Choice::Launch, Some(index)) => {
                let item = &mut self.items[index];
                shell::launch(&item.target);
                if item.is_app() && item.windows.is_empty() {
                    item.start_bounce();
                }
            }
            (Choice::TogglePin, Some(index)) => {
                self.items[index].toggle_pin();
                self.save_pins();
            }
            (Choice::CloseWindows, Some(index)) => {
                self.items[index].windows.iter().copied().for_each(apps::close);
            }
            _ => {}
        }
    }

    // --- Atualizações agendadas ---

    fn schedule(&mut self, timer: usize, delay: u32) {
        if !self.scheduled[timer] {
            self.scheduled[timer] = true;
            unsafe { SetTimer(Some(self.input), timer, delay, None) };
        }
    }

    fn timer(&mut self, timer: usize) {
        let Some(scheduled) = self.scheduled.get_mut(timer) else { return };
        *scheduled = false;
        let _ = unsafe { KillTimer(Some(self.input), timer) };
        match timer {
            TIMER_WINDOWS => self.refresh_windows(),
            TIMER_FULLSCREEN => self.update_visibility(),
            TIMER_CONFIG => self.reload_config(),
            TIMER_ICONS => self.reload_icons(),
            TIMER_GEOMETRY => self.check_geometry(),
            TIMER_HIDE if self.cursor.is_none() => {
                self.keep_open = false;
                self.dirty = true;
            }
            _ => {}
        }
    }

    fn sync_windows(&mut self) {
        let windows = apps::list();
        thumbnail::silence(windows.iter().map(|&(hwnd, _)| hwnd), self.config.dock.minimize_effect);
        items::sync(&mut self.items, windows);
    }

    /// Ícone da janela na dock, para o efeito de minimizar. `None` se ele não deve aparecer.
    fn lamp_target(&self, window: HWND) -> Option<lamp::Target> {
        if !self.config.dock.minimize_effect || self.hidden {
            return None;
        }
        let index = self.items.iter().position(|item| item.windows.contains(&window))?;
        let metrics = self.metrics();
        // Escondida, a dock recebe a janela pela borda da tela.
        let bottom = (self.area.bottom - self.area.top) as f32;
        let y = if self.reveal > 0.5 { self.bar_bottom() - metrics.pad - metrics.icon / 2.0 } else { bottom };
        Some(lamp::Target {
            x: self.area.left + self.layout(None).cells[index].center() as i32,
            y: self.area.top + y as i32,
            width: metrics.icon * 0.7,
            dock: self.canvas,
        })
    }

    fn refresh_windows(&mut self) {
        crate::bar::active_changed();
        self.sync_windows();
        if let Some(surface) = &self.surface {
            for item in self.items.iter_mut().filter(|item| item.label.is_none()) {
                item.load_graphics(surface, LABEL_SIZE * self.scale);
            }
        }
        self.dirty = true;
        self.update_visibility();
    }

    fn update_visibility(&mut self) {
        let hidden = apps::fullscreen_on(self.monitor);
        if hidden != self.hidden {
            self.hidden = hidden;
            if hidden {
                popover::close();
            }
            self.cursor = None;
            self.dirty = true;
            let command = if hidden { SW_HIDE } else { SW_SHOWNOACTIVATE };
            unsafe {
                let _ = ShowWindow(self.canvas, command);
                let _ = ShowWindow(self.input, command);
            }
        }
        crate::bar::check_fullscreen();
        crate::bar::uncover(self.items.iter().flat_map(|item| item.windows.iter().copied()));
    }

    /// A pasta de ícones do usuário ou o tema mudou.
    fn reload_icons(&mut self) {
        if let Some(surface) = &self.surface {
            for item in &mut self.items {
                item.load_graphics(surface, LABEL_SIZE * self.scale);
            }
        }
        self.dirty = true;
        icons::refresh();
    }

    fn reload_config(&mut self) {
        match Config::load() {
            Ok(config) if config != self.config => {
                let taskbar_changed = config.dock.replace_taskbar != self.config.dock.replace_taskbar;
                if config.appearance.windows_icons != self.config.appearance.windows_icons {
                    icons::set_enabled(config.appearance.windows_icons);
                }
                crate::render::set_font(&config.appearance.font);
                crate::bar::configure(&config.bar);
                self.config = config;
                if taskbar_changed {
                    self.apply_taskbar();
                }
                self.sync_windows();
                self.rebuild_or_retry();
            }
            Ok(_) => {}
            Err(error) => eprintln!("configuração ignorada: {error}"),
        }
    }
}
