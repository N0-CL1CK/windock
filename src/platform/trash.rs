//! Lixeira do Windows: se há algo nela e como esvaziar.

use super::shared::Shared;
use windows::Win32::{
    Foundation::*,
    System::{Com::*, LibraryLoader::GetModuleHandleW},
    UI::{Shell::*, WindowsAndMessaging::*},
};
use windows::core::{Result, w};

/// Enquanto não se sabe, considera que há algo: esvaziar uma Lixeira vazia não faz nada.
static FULL: Shared<bool> = Shared::new(true);

const MSG_CHANGED: u32 = WM_APP + 1;
const TIMER_READ: usize = 1;
/// Apagar muitos arquivos gera uma rajada de avisos, e a consulta pode levar quase um segundo.
const DELAY: u32 = 400;

pub fn start() {
    std::thread::spawn(|| {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        FULL.set(read());
        if let Err(error) = watch() {
            eprintln!("mudanças na Lixeira não serão percebidas: {error}");
        }
    });
}

/// Há algo na Lixeira.
pub fn is_full() -> bool {
    FULL.get()
}

/// O próprio Windows pergunta antes de apagar e mostra o andamento.
pub fn empty() {
    std::thread::spawn(|| unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // Cancelar também chega como erro; não há o que fazer nos dois casos.
        let _ = SHEmptyRecycleBinW(None, None, 0);
        CoUninitialize();
    });
}

/// Consulta o Windows na hora. Pode levar quase um segundo.
pub fn read() -> bool {
    let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    let result = unsafe { SHQueryRecycleBinW(None, &mut info) };
    #[cfg(test)]
    println!("lida: {} itens", info.i64NumItems);
    match result {
        Ok(()) => info.i64NumItems > 0,
        Err(_) => true,
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        // Cada aviso reinicia a espera.
        MSG_CHANGED => _ = unsafe { SetTimer(Some(hwnd), TIMER_READ, DELAY, None) },
        WM_TIMER => {
            let _ = unsafe { KillTimer(Some(hwnd), TIMER_READ) };
            FULL.set(read());
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

fn watch() -> Result<()> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("MacosGuiTrash");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        });
        let parent = Some(HWND_MESSAGE);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            class,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            parent,
            None,
            Some(instance),
            None,
        )?;
        let folder = SHGetKnownFolderIDList(&FOLDERID_RecycleBinFolder, 0, None)?;
        let entry = SHChangeNotifyEntry { pidl: folder, fRecursive: true.into() };
        let sources = SHCNRF_ShellLevel | SHCNRF_InterruptLevel;
        let id = SHChangeNotifyRegister(hwnd, sources, SHCNE_ALLEVENTS.0 as i32, MSG_CHANGED, 1, &entry);
        CoTaskMemFree(Some(folder as *const _));
        if id == 0 {
            return Err(E_FAIL.into());
        }
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Só lê: `cargo test -- --ignored --nocapture real_trash`. Imprime as mudanças por 12 s.
    #[test]
    #[ignore]
    fn real_trash() {
        start();
        let mut last = None;
        for _ in 0..120 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if last != Some(is_full()) {
                last = Some(is_full());
                println!("há algo na Lixeira: {}", is_full());
            }
        }
    }
}
