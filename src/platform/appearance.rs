//! Tema claro ou escuro do Windows.

use super::shared::Shared;
use std::sync::{
    OnceLock,
    mpsc::{Receiver, Sender, channel},
};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::{Registry::*, Threading::*},
    UI::WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE},
};
use windows::core::{PCWSTR, Result, w};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct State {
    pub dark: bool,
}

static STATE: Shared<State> = Shared::new(State { dark: true });
/// Fila de gravação do tema, para os pedidos saírem na ordem sem travar a interface.
static WRITER: OnceLock<Sender<bool>> = OnceLock::new();

const KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");

fn read() -> State {
    let mut light = 0u32;
    let mut size = size_of::<u32>() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            KEY,
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&raw mut light as *mut _),
            Some(&mut size),
        )
    };
    State { dark: result.is_ok() && light == 0 }
}

pub fn start() {
    STATE.set(read());
    let (sender, receiver) = channel();
    if WRITER.set(sender).is_err() {
        return;
    }
    std::thread::spawn(move || write_requests(receiver));
    std::thread::spawn(|| {
        if let Err(error) = watch() {
            eprintln!("mudanças de tema não serão percebidas: {error}");
        }
    });
}

pub fn state() -> State {
    STATE.get()
}

pub fn set_dark(dark: bool) {
    let Some(writer) = WRITER.get() else { return };
    // Mostra o pedido na hora.
    STATE.set(State { dark });
    let _ = writer.send(dark);
}

/// Dorme até o registro mudar; o aviso é armado antes da leitura para nenhuma mudança escapar.
fn watch() -> Result<()> {
    unsafe {
        let mut key = HKEY::default();
        RegOpenKeyExW(HKEY_CURRENT_USER, KEY, None, KEY_NOTIFY, &mut key).ok()?;
        let changed = CreateEventW(None, false, false, None)?;
        loop {
            RegNotifyChangeKeyValue(key, false, REG_NOTIFY_CHANGE_LAST_SET, Some(changed), true).ok()?;
            STATE.set(read());
            WaitForSingleObject(changed, INFINITE);
        }
    }
}

fn write_requests(receiver: Receiver<bool>) {
    while let Ok(first) = receiver.recv() {
        let dark = receiver.try_iter().last().unwrap_or(first);
        if let Err(error) = write(dark) {
            eprintln!("tema não alterado: {error}");
            STATE.set(read());
        }
    }
}

fn write(dark: bool) -> Result<()> {
    let light = u32::from(!dark);
    for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
        unsafe {
            let data = (&raw const light).cast();
            RegSetKeyValueW(HKEY_CURRENT_USER, KEY, name, REG_DWORD.0, Some(data), 4).ok()?;
        }
    }
    // Uma mensagem com texto não pode ser apenas postada; o limite por janela evita travar em um
    // app que não responde.
    let area = w!("ImmersiveColorSet");
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(area.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            200,
            None,
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Só leitura. `cargo test -- --ignored --nocapture real_appearance`
    #[test]
    #[ignore]
    fn real_appearance() {
        start();
        std::thread::sleep(std::time::Duration::from_millis(300));
        println!("tema escuro: {}", state().dark);
    }
}
