//! Bateria e ações de energia.

use super::shared::Shared;
use std::{ffi::c_void, ptr::null_mut, sync::Once};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, LUID},
    Security::*,
    System::{
        Power::*,
        Shutdown::*,
        Threading::{GetCurrentProcess, OpenProcessToken},
    },
    UI::WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC},
};
use windows::core::{Error, GUID, Result};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Battery {
    /// De 0 a 100.
    pub percent: u8,
    pub charging: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Lock,
    SignOut,
    Sleep,
    Restart,
    ShutDown,
}

static STATE: Shared<Option<Battery>> = Shared::new(None);

/// `GUID_BATTERY_PERCENTAGE_REMAINING` e `GUID_ACDC_POWER_SOURCE`.
const SETTINGS: [GUID; 2] = [
    GUID::from_u128(0xa7ad8041_b45a_4cae_87a3_eecbb468a9e1),
    GUID::from_u128(0x5d3e9a59_e9d5_4b00_a6bd_ff34ff516548),
];

pub fn start() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        refresh();
        // O Windows chama `on_change` em threads dele: não precisa de janela nem de thread própria.
        // Os registros valem até o processo terminar, por isso os parâmetros nunca são liberados.
        let parameters = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(on_change),
            Context: null_mut(),
        }));
        let recipient = HANDLE((parameters as *mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS).cast());
        let mut handle = null_mut();
        unsafe {
            for setting in &SETTINGS {
                let _ =
                    PowerSettingRegisterNotification(setting, DEVICE_NOTIFY_CALLBACK, recipient, &mut handle);
            }
            let _ = PowerRegisterSuspendResumeNotification(DEVICE_NOTIFY_CALLBACK, recipient, &mut handle);
        }
    });
}

unsafe extern "system" fn on_change(_: *const c_void, kind: u32, _: *const c_void) -> u32 {
    refresh();
    // Ao voltar da suspensão, o relógio da barra está atrasado.
    if kind == PBT_APMRESUMEAUTOMATIC {
        crate::ui::post_wake();
    }
    0
}

fn refresh() {
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) }.is_ok() {
        STATE.set(battery(&status));
    }
}

fn battery(status: &SYSTEM_POWER_STATUS) -> Option<Battery> {
    // Indicador 128: não há bateria. O valor 255 significa desconhecido, nos dois campos.
    if status.BatteryFlag & 128 != 0 || status.BatteryLifePercent > 100 {
        return None;
    }
    let percent = status.BatteryLifePercent;
    // O bit 8 é "carregando"; alguns computadores só informam que estão na tomada.
    let charging = status.BatteryFlag & 8 != 0 || (status.ACLineStatus == 1 && percent < 100);
    Some(Battery { percent, charging })
}

/// `None` em computadores sem bateria.
pub fn state() -> Option<Battery> {
    STATE.get()
}

/// Volta na hora. Nenhuma ação força os apps a fechar: eles ainda podem pedir para salvar.
pub fn perform(action: Action) {
    // Em outra thread porque `SetSuspendState` só volta quando o computador acorda.
    std::thread::spawn(move || {
        if let Err(error) = run(action) {
            eprintln!("ação de energia não realizada: {error}");
        }
    });
}

fn run(action: Action) -> Result<()> {
    let reason = SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED;
    unsafe {
        match action {
            Action::Lock => LockWorkStation(),
            Action::SignOut => ExitWindowsEx(EWX_LOGOFF, reason),
            Action::Sleep => {
                enable_shutdown_privilege()?;
                // Suspender (não hibernar), sem forçar e mantendo os eventos de despertar.
                if SetSuspendState(0, 0, 0) == 0 { Err(Error::from_thread()) } else { Ok(()) }
            }
            Action::Restart => {
                enable_shutdown_privilege()?;
                ExitWindowsEx(EWX_REBOOT, reason)
            }
            Action::ShutDown => {
                enable_shutdown_privilege()?;
                ExitWindowsEx(EWX_POWEROFF, reason)
            }
        }
    }
}

/// Desligar, reiniciar e suspender exigem um privilégio que começa desligado no processo.
unsafe fn enable_shutdown_privilege() -> Result<()> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token)?;
        let mut luid = LUID::default();
        let result = LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut luid).and_then(|()| {
            let privilege = LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED };
            let privileges = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [privilege] };
            AdjustTokenPrivileges(token, false, Some(&privileges), 0, None, None)
        });
        let _ = CloseHandle(token);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(ac: u8, flag: u8, percent: u8) -> SYSTEM_POWER_STATUS {
        SYSTEM_POWER_STATUS {
            ACLineStatus: ac,
            BatteryFlag: flag,
            BatteryLifePercent: percent,
            ..Default::default()
        }
    }

    #[test]
    fn battery_from_status() {
        assert_eq!(battery(&status(0, 1, 80)), Some(Battery { percent: 80, charging: false }));
        assert_eq!(battery(&status(1, 8, 40)), Some(Battery { percent: 40, charging: true }));
        assert_eq!(battery(&status(1, 0, 60)), Some(Battery { percent: 60, charging: true }));
        assert_eq!(battery(&status(1, 0, 100)), Some(Battery { percent: 100, charging: false }));
        assert_eq!(battery(&status(1, 128, 255)), None);
        assert_eq!(battery(&status(255, 255, 255)), None);
    }

    /// Só lê: `cargo test -- --ignored --nocapture real_battery`.
    #[test]
    #[ignore]
    fn real_battery() {
        start();
        std::thread::sleep(std::time::Duration::from_secs(1));
        println!("bateria: {:?}", state());
    }
}
