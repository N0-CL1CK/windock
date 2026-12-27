//! Janelas abertas dos aplicativos.

use super::{monitors::Monitor, shell, thumbnail};
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, HWND, LPARAM, POINT, RECT, WPARAM},
    Graphics::{
        Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
        Gdi::*,
    },
    Storage::Packaging::Appx::GetApplicationUserModelId,
    System::Threading::{
        GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    },
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON},
        WindowsAndMessaging::*,
    },
};
use windows::core::{BOOL, PWSTR};

/// Aplicativo dono de uma janela.
#[derive(Debug, Clone, PartialEq)]
pub struct AppIdentity {
    /// Compara apps entre si.
    pub key: String,
    /// Caminho que o Windows usa para abrir o app.
    pub target: String,
    /// De onde tirar o ícone.
    pub icon: String,
}

impl AppIdentity {
    pub fn from_exe(path: &str) -> Self {
        Self { key: path.to_lowercase(), target: path.to_owned(), icon: path.to_owned() }
    }

    pub fn from_aumid(aumid: &str) -> Self {
        let target = format!("shell:AppsFolder\\{aumid}");
        Self { key: aumid.to_lowercase(), icon: target.clone(), target }
    }
}

/// Todas as janelas de nível superior, da mais à frente para a mais ao fundo.
fn top_level() -> Vec<HWND> {
    unsafe extern "system" fn collect(hwnd: HWND, out: LPARAM) -> BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<HWND>) };
        out.push(hwnd);
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut all as isize)) };
    all
}

/// Janelas que apareceriam no Alt+Tab, da mais recente para a mais antiga.
pub fn list() -> Vec<(HWND, AppIdentity)> {
    top_level()
        .into_iter()
        .filter(|&hwnd| is_app_window(hwnd))
        .filter_map(|hwnd| Some((hwnd, identify(hwnd)?)))
        .collect()
}

/// App da janela ativa; a área de trabalho conta como o Explorador. `None` para janelas do
/// próprio programa, menus e barras do Windows.
pub fn active() -> Option<AppIdentity> {
    let active = unsafe { GetForegroundWindow() };
    if active.is_invalid() {
        return None;
    }
    if is_desktop(active) {
        return Some(AppIdentity::from_exe(&shell::explorer_path()));
    }
    // Caixas de diálogo não contam como janela de app; vale a dona delas.
    let owner = unsafe { GetAncestor(active, GA_ROOTOWNER) };
    [active, owner].into_iter().find(|&hwnd| is_app_window(hwnd)).and_then(identify)
}

fn is_app_window(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || GetWindowTextLengthW(hwnd) == 0 {
            return false;
        }
        let style = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
        let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
        let forced = style.contains(WS_EX_APPWINDOW);
        if !forced && (owned || style.contains(WS_EX_TOOLWINDOW) || style.contains(WS_EX_NOACTIVATE)) {
            return false;
        }
        !is_cloaked(hwnd) && !is_desktop(hwnd)
    }
}

/// Janelas de apps do Windows continuam existindo depois de fechadas, mas não são compostas.
pub fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    let _ = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &raw mut cloaked as *mut c_void, 4) };
    cloaked != 0
}

fn is_desktop(hwnd: HWND) -> bool {
    let mut name = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut name) } as usize;
    matches!(String::from_utf16_lossy(&name[..len]).as_str(), "Progman" | "WorkerW")
}

fn identify(hwnd: HWND) -> Option<AppIdentity> {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == GetCurrentProcessId() {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let identity = identify_process(hwnd, process);
        let _ = CloseHandle(process);
        identity
    }
}

unsafe fn identify_process(hwnd: HWND, process: HANDLE) -> Option<AppIdentity> {
    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut len).ok()?;
        let exe = String::from_utf16_lossy(&buffer[..len as usize]);
        // Apps UWP dividem um mesmo processo hospedeiro; só a janela diz qual é o app.
        if exe.to_lowercase().ends_with("\\applicationframehost.exe") {
            return shell::window_aumid(hwnd).map(|id| AppIdentity::from_aumid(&id));
        }
        let mut len = buffer.len() as u32;
        if GetApplicationUserModelId(process, &mut len, Some(PWSTR(buffer.as_mut_ptr()))) == ERROR_SUCCESS {
            let aumid = String::from_utf16_lossy(&buffer[..len.saturating_sub(1) as usize]);
            let mut identity = AppIdentity::from_aumid(&aumid);
            // O ícone do executável vem sem a placa que o Windows põe nos apps empacotados.
            if shell::has_icon(&exe) {
                identity.icon = exe;
            }
            return Some(identity);
        }
        let mut identity = AppIdentity::from_exe(&exe);
        if shell::is_own(&exe) {
            // O programa não tem ícone próprio; a janela dele é a de configurações.
            identity.icon = shell::SETTINGS_ICON.into();
        }
        Some(identity)
    }
}

pub fn title(hwnd: HWND) -> String {
    let mut text = [0u16; 512];
    let len = unsafe { GetWindowTextW(hwnd, &mut text) } as usize;
    String::from_utf16_lossy(&text[..len])
}

pub fn focus(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Desce a janela se o topo dela estiver sob a `bar` de `monitor`: sem alcançar o título, não dá
/// para movê-la.
/// O Windows só respeita o espaço reservado nas janelas maximizadas.
pub fn uncover(hwnd: HWND, bar: RECT, monitor: &Monitor) {
    /// Uma janela que insiste em voltar não pode virar uma disputa.
    const PAUSE: Duration = Duration::from_secs(1);
    thread_local! {
        static MOVED: RefCell<HashMap<isize, Instant>> = RefCell::default();
    }
    unsafe {
        let Some(frame) = thumbnail::read_frame(hwnd) else { return };
        // No meio de um arraste, espera o botão ser solto.
        let dragging = GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0;
        if dragging || IsZoomed(hwnd).as_bool() || !is_covered(frame.visible, bar, monitor.screen) {
            return;
        }
        // Entre dois monitores, só conta a barra daquele onde está o título.
        let (left, right) = (frame.visible.left, frame.visible.right);
        let title = POINT { x: left + (right - left) / 2, y: frame.visible.top };
        let mut home = MonitorFromPoint(title, MONITOR_DEFAULTTONULL);
        if home.is_invalid() {
            home = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        }
        if home != monitor.handle {
            return;
        }
        let recent = MOVED.with_borrow_mut(|moved| {
            moved.retain(|_, at| at.elapsed() < PAUSE);
            moved.insert(hwnd.0 as isize, Instant::now()).is_some()
        });
        if !recent {
            let top = frame.window.top + bar.bottom - frame.visible.top;
            let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
            let _ = SetWindowPos(hwnd, None, frame.window.left, top, 0, 0, flags);
        }
    }
}

fn is_covered(window: RECT, bar: RECT, screen: RECT) -> bool {
    let below = window.top >= bar.bottom || window.bottom <= bar.bottom;
    let beside = window.left >= bar.right || window.right <= bar.left;
    // Jogos e vídeos em tela cheia cobrem a barra de propósito.
    let fullscreen = window.left <= screen.left
        && window.top <= screen.top
        && window.right >= screen.right
        && window.bottom >= screen.bottom;
    !below && !beside && !fullscreen
}

/// Pede para a janela fechar. O app ainda pode perguntar se deve salvar.
pub fn close(hwnd: HWND) {
    let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
}

/// Minimiza se o app já estiver ativo; senão, devolve a janela que deve vir para frente.
pub fn toggle(windows: &[HWND]) -> Option<HWND> {
    let &recent = windows.first()?;
    unsafe {
        let active = GetForegroundWindow();
        if windows.contains(&active) && !IsIconic(active).as_bool() {
            let _ = ShowWindowAsync(active, SW_MINIMIZE);
            return None;
        }
        Some(windows.iter().copied().find(|&w| !IsIconic(w).as_bool()).unwrap_or(recent))
    }
}

/// Indica se um app ocupa o monitor inteiro, como em jogos e vídeos. Continua valendo enquanto se
/// trabalha em outro monitor.
pub fn fullscreen_on(monitor: HMONITOR) -> bool {
    unsafe {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return false;
        }
        let screen = info.rcMonitor;
        let here = |hwnd| MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) == monitor;
        let active = GetForegroundWindow();
        if !active.is_invalid() && !is_desktop(active) && IsWindowVisible(active).as_bool() && here(active) {
            return fills(active, screen);
        }
        for hwnd in top_level().into_iter().filter(|&hwnd| is_app_window(hwnd)) {
            if IsIconic(hwnd).as_bool() || !here(hwnd) {
                continue;
            }
            let style = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
            // Camadas que deixam o mouse passar são enfeites de outro programa.
            if style.contains(WS_EX_TRANSPARENT) {
                continue;
            }
            if fills(hwnd, screen) {
                return true;
            }
            // Um vídeo flutuante não tira da frente o app em tela cheia.
            if !style.contains(WS_EX_TOPMOST) {
                return false;
            }
        }
        false
    }
}

fn fills(hwnd: HWND, screen: RECT) -> bool {
    unsafe {
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return false;
        }
        // Janelas maximizadas também passam das bordas; não contam.
        let style = WINDOW_STYLE(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32);
        let maximized = IsZoomed(hwnd).as_bool() && style.contains(WS_THICKFRAME);
        !maximized
            && !style.contains(WS_CAPTION)
            && rect.left <= screen.left
            && rect.top <= screen.top
            && rect.right >= screen.right
            && rect.bottom >= screen.bottom
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_title_under_the_bar_is_covered() {
        let rect = |left, top, right, bottom| RECT { left, top, right, bottom };
        let (bar, screen) = (rect(0, 0, 2560, 28), rect(0, 0, 2560, 1440));
        let covered = |window| is_covered(window, bar, screen);
        assert!(covered(rect(-1, -8, 1917, 1033)));
        assert!(covered(rect(100, 27, 900, 600)));
        assert!(covered(rect(0, 0, 2560, 1400)));
        // Abaixo da barra, em outro monitor, acima da tela e em tela cheia.
        assert!(!covered(rect(100, 28, 900, 600)));
        assert!(!covered(rect(2560, 0, 4480, 1000)));
        assert!(!covered(rect(100, -900, 900, 0)));
        assert!(!covered(screen));
    }

    /// Só lê: `cargo test -- --ignored --nocapture real_fullscreen`.
    #[test]
    #[ignore]
    fn real_fullscreen() {
        for monitor in crate::platform::monitors::list() {
            println!("{monitor:?} tela cheia: {}", fullscreen_on(monitor.handle));
        }
    }
}
