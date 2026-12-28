//! Ações sobre o Explorador do Windows que o usuário pede: permissão de administrador, miniaturas
//! guardadas e reinício.

use super::shell;
use std::time::Duration;
use windows::Win32::{
    Foundation::*,
    System::{Com::*, Registry::*, RestartManager::*, Threading::*},
    UI::{
        Input::KeyboardAndMouse::GetActiveWindow, LegacyWindowsEnvironmentFeatures::*, Shell::*,
        WindowsAndMessaging::*,
    },
};
use windows::core::{GUID, HSTRING, PCWSTR, PWSTR, Result, w};

/// Abre este programa como administrador, com o pedido do Windows, e espera ele terminar.
pub fn run_as_administrator(arguments: &str) -> std::result::Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let (exe, arguments) = (HSTRING::from(exe.as_path()), HSTRING::from(arguments));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        hwnd: unsafe { GetActiveWindow() },
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    let mut code = 1;
    unsafe {
        ShellExecuteExW(&mut info).map_err(|error| {
            if error.code() == ERROR_CANCELLED.to_hresult() {
                "a permissão de administrador não foi dada".to_owned()
            } else {
                error.to_string()
            }
        })?;
        WaitForSingleObject(info.hProcess, INFINITE);
        let _ = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
    }
    if code == 0 { Ok(()) } else { Err("a troca falhou".into()) }
}

/// O item Miniaturas da Limpeza de Disco.
const THUMBNAILS: PCWSTR =
    w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\VolumeCaches\\Thumbnail Cache");
const THUMBNAIL_CLEANER: GUID = GUID::from_u128(0x889900c3_59f3_4c2f_ae21_a409ea01e605);

/// Prepara a limpeza e devolve quantos bytes há para apagar.
fn thumbnail_cleaner() -> Result<(IEmptyVolumeCache, u64)> {
    unsafe {
        let cleaner: IEmptyVolumeCache = CoCreateInstance(&THUMBNAIL_CLEANER, None, CLSCTX_INPROC_SERVER)?;
        let mut key = HKEY::default();
        RegOpenKeyExW(HKEY_LOCAL_MACHINE, THUMBNAILS, None, KEY_READ, &mut key).ok()?;
        let drive = HSTRING::from(std::env::var("SystemDrive").unwrap_or("C:".into()));
        let (mut name, mut description) = (PWSTR::null(), PWSTR::null());
        let mut flags = EMPTY_VOLUME_CACHE_FLAGS::default();
        let ready = cleaner.Initialize(key, &drive, &mut name, &mut description, &mut flags);
        CoTaskMemFree(Some(name.0 as *const _));
        CoTaskMemFree(Some(description.0 as *const _));
        let _ = RegCloseKey(key);
        ready?;
        let mut size = 0;
        cleaner.GetSpaceUsed(&mut size, None)?;
        Ok((cleaner, size))
    }
}

/// Apaga as miniaturas guardadas, que o Windows refaz conforme o uso. Ele prefere uma prévia antiga
/// ao ícone novo da pasta.
pub fn clear_thumbnails() -> Result<()> {
    let (cleaner, size) = thumbnail_cleaner()?;
    unsafe {
        cleaner.Purge(size, None)?;
        let _ = cleaner.Deactivate();
    }
    Ok(())
}

/// Fecha e abre o Explorador do jeito que os instaladores fazem, sem forçar: ele pode recusar.
pub fn restart() -> Result<()> {
    unsafe {
        let mut session = 0;
        let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
        RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr())).ok()?;
        let result = restart_in(session);
        let _ = RmEndSession(session);
        result
    }
}

unsafe fn restart_in(session: u32) -> Result<()> {
    unsafe {
        let process = shell_process()?;
        RmRegisterResources(session, None, Some(&[process]), None).ok()?;
        let closed = RmShutdown(session, 0, None).ok();
        let _ = RmRestart(session, None, None);
        // Sem o Explorador não há área de trabalho: se ele não voltou, é aberto aqui.
        for _ in 0..50 {
            if !GetShellWindow().is_invalid() {
                return closed;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = std::process::Command::new(shell::explorer_path()).spawn();
        closed
    }
}

unsafe fn shell_process() -> Result<RM_UNIQUE_PROCESS> {
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut id));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id)?;
        let [mut started, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
        let times = GetProcessTimes(process, &mut started, &mut ended, &mut kernel, &mut user);
        let _ = CloseHandle(process);
        times?;
        Ok(RM_UNIQUE_PROCESS { dwProcessId: id, ProcessStartTime: started })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Só lê: não apaga miniaturas nem fecha o Explorador.
    /// `cargo test -- --ignored --nocapture explorer_is_reachable`
    #[test]
    #[ignore]
    fn explorer_is_reachable() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let (_, size) = thumbnail_cleaner().unwrap();
        let process = unsafe { shell_process() }.unwrap();
        println!("{size} bytes de miniaturas; Explorador {}", process.dwProcessId);
        assert!(process.dwProcessId != 0);
    }
}
