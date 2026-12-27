//! Início junto com o Windows, por um atalho na pasta Inicializar do usuário.

use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};
use windows::Win32::{
    System::{Com::*, Registry::*},
    UI::Shell::{IShellLinkW, ShellLink},
};
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};

const NAME: PCWSTR = w!("MacOS GUI.lnk");
/// Onde o Gerenciador de Tarefas anota os atalhos que o usuário desativou.
const APPROVED: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\StartupFolder");

fn link() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
        .join("Microsoft\\Windows\\Start Menu\\Programs\\Startup\\MacOS GUI.lnk")
}

pub fn enabled() -> bool {
    link().exists() && !blocked()
}

/// Desativado pelo Gerenciador de Tarefas: o primeiro byte é ímpar.
fn blocked() -> bool {
    let mut data = [0u8; 12];
    let mut size = data.len() as u32;
    let out = Some(data.as_mut_ptr().cast());
    let result = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, APPROVED, NAME, RRF_RT_REG_BINARY, None, out, Some(&mut size))
    };
    result.is_ok() && data[0] & 1 == 1
}

pub fn set(enabled: bool) -> std::result::Result<(), String> {
    if !enabled {
        return match std::fs::remove_file(link()) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error.to_string()),
            _ => Ok(()),
        };
    }
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    write(&link(), &exe).map_err(|error| error.message())?;
    if blocked() {
        let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME) };
    }
    Ok(())
}

fn write(link: &Path, exe: &Path) -> Result<()> {
    unsafe {
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shell.SetPath(&HSTRING::from(exe))?;
        if let Some(folder) = exe.parent() {
            shell.SetWorkingDirectory(&HSTRING::from(folder))?;
        }
        shell.cast::<IPersistFile>()?.Save(&HSTRING::from(link), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_points_to_the_program() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let link = std::env::temp_dir().join("macos-gui-teste.lnk");
        let exe = std::env::current_exe().unwrap();
        write(&link, &exe).unwrap();
        let target = crate::platform::shell::resolve(link.to_str().unwrap()).unwrap().unwrap().target;
        std::fs::remove_file(link).unwrap();
        assert!(target.eq_ignore_ascii_case(exe.to_str().unwrap()));
    }
}
