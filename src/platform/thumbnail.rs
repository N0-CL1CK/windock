//! Imagem de janelas minimizadas e controle da animação que o Windows faz com elas.
//!
//! O Windows guarda a última imagem de cada janela minimizada e a mostra em uma janela nossa
//! (miniatura do DWM). Nada é injetado nem lido do outro programa.

use super::shell::IconPixels;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    ffi::c_void,
};
use windows::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};
use windows::core::{BOOL, Result, w};

/// Inclui o conteúdo desenhado pela placa de vídeo. Falta no crate `windows`.
const PW_RENDERFULLCONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);

/// À esquerda de qualquer monitor.
const OFF_SCREEN: i32 = -40_000;

/// Onde uma janela estava antes de minimizar.
#[derive(Clone, Copy, PartialEq)]
pub struct Frame {
    /// Com as bordas invisíveis que o Windows usa para redimensionar.
    pub window: RECT,
    pub visible: RECT,
}

#[derive(Default)]
struct Known {
    frames: HashMap<isize, Frame>,
    /// Janelas em que a animação do Windows foi desligada por nós.
    silenced: HashSet<isize>,
    /// Miniatura da janela ativa, pronta para aparecer assim que ela for minimizada.
    standby: Option<Thumbnail>,
}

thread_local! {
    static KNOWN: RefCell<Known> = RefCell::default();
}

/// Anota a posição da janela ativa. Uma janela já minimizada não a informa mais.
pub fn track(hwnd: HWND) {
    let key = hwnd.0 as isize;
    let Some(frame) = read_frame(hwnd) else { return };
    let missing = KNOWN.with_borrow_mut(|known| {
        known.frames.insert(key, frame);
        known.silenced.contains(&key) && known.standby.as_ref().is_none_or(|ready| ready.source != hwnd)
    });
    if missing {
        // Sem manter o empréstimo: criar uma janela processa mensagens.
        let ready = Thumbnail::prepare(hwnd).ok();
        let old = KNOWN.with_borrow_mut(|known| std::mem::replace(&mut known.standby, ready));
        drop(old);
    }
}

/// Posição anotada, se o efeito puder ser usado nesta janela.
pub fn frame(hwnd: HWND) -> Option<Frame> {
    let key = hwnd.0 as isize;
    KNOWN.with_borrow(|known| known.silenced.contains(&key).then(|| known.frames.get(&key).copied())?)
}

/// `None` se a janela estiver minimizada.
pub fn read_frame(hwnd: HWND) -> Option<Frame> {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            return None;
        }
        let (mut window, mut visible) = (RECT::default(), RECT::default());
        GetWindowRect(hwnd, &mut window).ok()?;
        let out = (&raw mut visible).cast::<c_void>();
        DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, out, size_of::<RECT>() as u32).ok()?;
        if IsZoomed(hwnd).as_bool() {
            // Maximizada, a janela passa um pouco das bordas do monitor.
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(monitor, &mut info).ok().ok()?;
            let whole = visible;
            let _ = IntersectRect(&mut visible, &whole, &info.rcWork);
        }
        (!IsIconic(hwnd).as_bool() && !IsRectEmpty(&visible).as_bool()).then_some(Frame { window, visible })
    }
}

/// Desliga a animação do Windows nas janelas abertas, ou a devolve. Janelas que recusam, como as de
/// programas abertos como administrador, continuam com a animação do Windows.
pub fn silence(windows: impl Iterator<Item = HWND>, enabled: bool) {
    let open: Vec<HWND> = windows.collect();
    let unused = KNOWN.with_borrow_mut(|known| {
        known.frames.retain(|key, _| open.iter().any(|hwnd| hwnd.0 as isize == *key));
        known.silenced.retain(|key| open.iter().any(|hwnd| hwnd.0 as isize == *key));
        for &hwnd in &open {
            let key = hwnd.0 as isize;
            if enabled && !known.silenced.contains(&key) && set_transitions(hwnd, false) {
                known.silenced.insert(key);
            } else if !enabled && known.silenced.remove(&key) {
                set_transitions(hwnd, true);
            }
        }
        known.standby.take_if(|ready| !known.silenced.contains(&(ready.source.0 as isize)))
    });
    drop(unused);
    let active = unsafe { GetForegroundWindow() };
    if enabled && open.contains(&active) {
        track(active);
    }
}

/// Solta a miniatura preparada, no encerramento do programa.
pub fn shutdown() {
    drop(KNOWN.take());
}

/// Devolve a animação a todas as janelas do sistema. Usada também pelo guardião, que não sabe quais
/// foram alteradas.
pub fn restore_transitions() {
    unsafe extern "system" fn restore(hwnd: HWND, _: LPARAM) -> BOOL {
        set_transitions(hwnd, true);
        true.into()
    }
    let _ = unsafe { EnumWindows(Some(restore), LPARAM(0)) };
}

fn set_transitions(hwnd: HWND, enabled: bool) -> bool {
    let disabled = BOOL::from(!enabled);
    let value = (&raw const disabled).cast();
    unsafe { DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, value, 4) }.is_ok()
}

/// Janela sem foco e sem cliques, logo abaixo de `above` na pilha.
pub fn layer(above: Option<HWND>, rect: RECT) -> Result<HWND> {
    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("MacosGuiLayer");
        // Registrar de novo a mesma classe falha sem consequências.
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        });
        let style = WS_EX_NOREDIRECTIONBITMAP
            | WS_EX_TRANSPARENT
            | WS_EX_LAYERED
            | WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE;
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        let (left, top) = (rect.left, rect.top);
        let title = w!("Layer");
        let hwnd = CreateWindowExW(
            style,
            class,
            title,
            WS_POPUP,
            left,
            top,
            width,
            height,
            None,
            None,
            Some(instance),
            None,
        )?;
        SetWindowPos(hwnd, above, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)?;
        Ok(hwnd)
    }
}

/// Miniatura em tamanho real de uma janela, em uma janela própria.
pub struct Thumbnail {
    source: HWND,
    host: HWND,
    id: isize,
}

impl Thumbnail {
    /// Fora da tela, mas nunca escondida. O Windows só cria a imagem da miniatura quando a janela que
    /// a hospeda já foi mostrada; sem ela, o gerenciador de janelas dele cai (`udwm.dll`,
    /// `GetSurfaceFromThumbnail`) se animar a janela de origem.
    fn prepare(source: HWND) -> Result<Self> {
        let (left, top) = (OFF_SCREEN, 0);
        let host = layer(None, RECT { left, top, right: left + 1, bottom: top + 1 })?;
        let mut thumbnail = Self { source, host, id: 0 };
        unsafe {
            let _ = ShowWindow(host, SW_SHOWNOACTIVATE);
            // Espera o gerenciador de janelas saber que ela está à vista.
            DwmFlush()?;
            thumbnail.id = DwmRegisterThumbnail(host, source)?;
        }
        Ok(thumbnail)
    }

    /// Mostra a miniatura no lugar da janela, logo abaixo de `above`, ou fora da tela.
    pub fn show(source: HWND, frame: Frame, above: HWND, on_screen: bool) -> Result<Self> {
        let ready = KNOWN.with_borrow_mut(|known| known.standby.take_if(|ready| ready.source == source));
        let thumbnail = ready.map_or_else(|| Self::prepare(source), Ok)?;
        let RECT { left, top, right, bottom } = frame.visible;
        let left = if on_screen { left } else { OFF_SCREEN };
        thumbnail.fit(frame)?;
        let (width, height) = (right - frame.visible.left, bottom - top);
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        unsafe { SetWindowPos(thumbnail.host, Some(above), left, top, width, height, flags)? };
        Ok(thumbnail)
    }

    /// A imagem de uma janela minimizada inclui as bordas invisíveis; elas ficam fora da nossa.
    fn fit(&self, Frame { window, visible }: Frame) -> Result<SIZE> {
        unsafe {
            let size = DwmQueryThumbnailSourceSize(self.id)?;
            let near = |rect: RECT| (rect.right - rect.left - size.cx).abs();
            let shown = if near(window) <= near(visible) { window } else { visible };
            let properties = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                rcDestination: RECT {
                    left: shown.left - visible.left,
                    top: shown.top - visible.top,
                    right: shown.right - visible.left,
                    bottom: shown.bottom - visible.top,
                },
                opacity: 255,
                fVisible: true.into(),
                ..Default::default()
            };
            DwmUpdateThumbnailProperties(self.id, &properties)?;
            Ok(size)
        }
    }

    /// Copia a miniatura para a memória. Espera o Windows compô-la, por um ou dois quadros.
    pub fn capture(&self, frame: Frame) -> Result<IconPixels> {
        let RECT { left, top, right, bottom } = frame.visible;
        let (width, height) = (right - left, bottom - top);
        unsafe {
            let before = self.fit(frame)?;
            DwmFlush()?;
            // O tamanho informado pode mudar quando a janela termina de minimizar.
            if self.fit(frame)? != before {
                DwmFlush()?;
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    // Negativo: da primeira linha para a última.
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut::<c_void>();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let context = CreateCompatibleDC(None);
            let old = SelectObject(context, bitmap.into());
            let printed = PrintWindow(self.host, context, PW_RENDERFULLCONTENT);
            let _ = GdiFlush();
            let mut data =
                std::slice::from_raw_parts(bits.cast::<u8>(), (width * height * 4) as usize).to_vec();
            SelectObject(context, old);
            let _ = DeleteDC(context);
            let _ = DeleteObject(bitmap.into());
            printed.ok()?;
            data.iter_mut().skip(3).step_by(4).for_each(|alpha| *alpha = 255);
            Ok(IconPixels { width: width as u32, height: height as u32, data })
        }
    }
}

impl Drop for Thumbnail {
    fn drop(&mut self) {
        unsafe {
            if self.id != 0 {
                let _ = DwmUnregisterThumbnail(self.id);
            }
            let _ = DestroyWindow(self.host);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prepara a miniatura de uma janela vermelha, minimiza a janela e copia a imagem.
    /// `cargo test -- --ignored real_thumbnail`
    #[test]
    #[ignore]
    fn real_thumbnail() {
        unsafe {
            let (style, class) = (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Static"));
            let title = w!("macos-gui-teste");
            let source =
                CreateWindowExW(style, class, title, WS_POPUP, 40, 200, 120, 80, None, None, None, None)
                    .unwrap();
            set_transitions(source, false);
            let _ = ShowWindow(source, SW_SHOWNOACTIVATE);
            let context = GetDC(Some(source));
            let red = CreateSolidBrush(COLORREF(0x0000ff));
            FillRect(context, &RECT { right: 120, bottom: 80, ..Default::default() }, red);
            ReleaseDC(Some(source), context);
            let _ = GdiFlush();
            DwmFlush().unwrap();

            let frame = read_frame(source).unwrap();
            let ready = Thumbnail::prepare(source).unwrap();
            assert!(IsWindowVisible(ready.host).as_bool());
            KNOWN.with_borrow_mut(|known| known.standby = Some(ready));
            let _ = ShowWindow(source, SW_SHOWMINNOACTIVE);
            let above = layer(None, RECT::default()).unwrap();
            let shown = Thumbnail::show(source, frame, above, false).unwrap();
            let image = shown.capture(frame).unwrap();
            let middle = ((image.height / 2 * image.width + image.width / 2) * 4) as usize;
            println!("{}x{} {:?}", image.width, image.height, &image.data[middle..middle + 4]);
            assert_eq!(image.data[middle..middle + 4], [0, 0, 255, 255]);
            drop(shown);
            let _ = DestroyWindow(above);
            let _ = DestroyWindow(source);
            let _ = DeleteObject(red.into());
        }
    }
}
