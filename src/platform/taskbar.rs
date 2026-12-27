//! Esconde a barra de tarefas do Windows e garante que ela volte.
//!
//! Um segundo processo (guardião) espera o fim da dock. Se ela cair ou for morta, é ele que
//! devolve a barra e o espaço reservado. O estado original fica em um arquivo, para que a
//! restauração seja possível mesmo se os dois processos forem mortos juntos.

use super::{appbar::AppBar, thumbnail, toast};
use std::{
    io,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Mutex, PoisonError},
    time::Duration,
};
use windows::Win32::{
    Foundation::{CloseHandle, HWND, LPARAM},
    System::Threading::*,
    UI::{Shell::*, WindowsAndMessaging::*},
};
use windows::core::{PCWSTR, w};

/// Existe enquanto houver uma dock aberta.
pub const DOCK_MUTEX: PCWSTR = w!("Local\\MacosGuiDock");
pub const GUARD_ARGUMENT: &str = "--guard";

static GUARD: Mutex<Option<Child>> = Mutex::new(None);

/// Guarda o estado original e a janela da dock. A presença do arquivo indica que a barra precisa ser restaurada.
fn marker() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("macos-gui")
        .join("taskbar.restore")
}

fn bars() -> Vec<HWND> {
    let mut bars = Vec::new();
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut last = None;
        while let Ok(bar) = unsafe { FindWindowExW(None, last, class, None) } {
            if bar.is_invalid() {
                break;
            }
            bars.push(bar);
            last = Some(bar);
        }
    }
    bars
}

fn main_bar() -> Option<HWND> {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.ok()
}

fn message(id: u32, state: u32) -> Option<u32> {
    let mut data = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: main_bar()?,
        lParam: LPARAM(state as isize),
        ..Default::default()
    };
    Some(unsafe { SHAppBarMessage(id, &mut data) } as u32)
}

/// Lê "estado janela janela...". Se o arquivo estiver danificado, assume a barra sempre visível.
fn parse_marker(text: &str) -> (u32, Vec<isize>) {
    let mut fields = text.split_whitespace();
    let state = fields.next().and_then(|field| field.parse().ok()).unwrap_or(0);
    (state, fields.filter_map(|field| field.parse().ok()).collect())
}

fn join(windows: &[HWND]) -> Vec<String> {
    windows.iter().map(|window| (window.0 as isize).to_string()).collect()
}

fn release_all(windows: &[isize]) {
    windows.iter().for_each(|&window| AppBar::release_for(HWND(window as _)));
}

/// Só esconde a barra depois de garantir que ela pode ser restaurada.
pub fn hide(windows: &[HWND]) -> io::Result<()> {
    if GUARD.lock().unwrap_or_else(PoisonError::into_inner).is_none() {
        return Err(io::Error::other("o guardião não está ativo"));
    }
    let marker = marker();
    // Um arquivo que sobrou de uma queda tem o estado original; o atual já foi alterado por nós.
    let state = match std::fs::read_to_string(&marker) {
        Ok(text) => parse_marker(&text).0,
        Err(_) => message(ABM_GETSTATE, 0).ok_or(io::ErrorKind::NotFound)?,
    };
    std::fs::create_dir_all(marker.parent().unwrap_or(&marker))?;
    std::fs::write(&marker, format!("{state} {}", join(windows).join(" ")))?;
    // Em ocultação automática a barra não ocupa espaço na tela.
    message(ABM_SETSTATE, ABS_AUTOHIDE);
    keep_hidden();
    Ok(())
}

/// O Windows reexibe a barra ao abrir o Iniciar ou quando um app pede atenção.
pub fn keep_hidden() {
    for bar in bars() {
        unsafe {
            if IsWindowVisible(bar).as_bool() {
                let _ = ShowWindowAsync(bar, SW_HIDE);
            }
        }
    }
}

/// Devolve a barra ao estado original. Não faz nada se ela não foi alterada.
pub fn restore() {
    let marker = marker();
    let Ok(text) = std::fs::read_to_string(&marker) else { return };
    let (original, _) = parse_marker(&text);
    for bar in bars() {
        let _ = unsafe { ShowWindowAsync(bar, SW_SHOWNA) };
    }
    // Sem o Explorer não há como restaurar; o arquivo fica para a próxima tentativa.
    if message(ABM_SETSTATE, original).is_some() {
        let _ = std::fs::remove_file(marker);
    }
}

/// Restauração manual, para quando a dock e o guardião foram mortos juntos.
pub fn emergency_restore() {
    thumbnail::restore_transitions();
    toast::restore();
    if let Ok(text) = std::fs::read_to_string(marker()) {
        release_all(&parse_marker(&text).1);
        restore();
    }
}

/// `windows` são as janelas que reservam espaço na tela. Chamada de novo quando surge outra: o
/// guardião novo toma o lugar do anterior.
pub fn start_guard(windows: &[HWND]) -> io::Result<()> {
    let guard = Command::new(std::env::current_exe()?)
        .args([GUARD_ARGUMENT, &std::process::id().to_string()])
        .args(join(windows))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(DETACHED_PROCESS.0)
        .spawn()?;
    let previous = GUARD.lock().unwrap_or_else(PoisonError::into_inner).replace(guard);
    if let Some(mut previous) = previous {
        let _ = previous.kill();
    }
    Ok(())
}

/// Corpo do processo guardião: dorme até a dock terminar.
pub fn guard(dock: u32, windows: &[isize]) {
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, dock) {
            WaitForSingleObject(process, INFINITE);
            let _ = CloseHandle(process);
        }
        release_all(windows);
        // Outra dock pode ter assumido a barra; nesse caso ela tem o próprio guardião.
        std::thread::sleep(Duration::from_millis(200));
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, DOCK_MUTEX) {
            Ok(mutex) => drop(CloseHandle(mutex)),
            Err(_) => {
                restore();
                thumbnail::restore_transitions();
                toast::restore();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_marker_means_visible_taskbar() {
        assert_eq!(parse_marker("1 6235202 77"), (1, vec![6235202, 77]));
        assert_eq!(parse_marker("1"), (1, vec![]));
        assert_eq!(parse_marker("lixo"), (0, vec![]));
        assert_eq!(parse_marker(""), (0, vec![]));
    }
}
