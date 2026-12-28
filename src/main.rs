#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bar;
mod config;
mod dock;
mod icons;
mod island;
mod lamp;
mod platform;
mod popover;
mod render;
mod settings;
mod ui;

use icons::all_folders;
use platform::taskbar;
use windows::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError},
    System::{
        Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
        Threading::CreateMutexW,
    },
    UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
};
use windows::core::Result;

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [taskbar::GUARD_ARGUMENT, dock, ref windows @ ..] => {
            let windows: Vec<isize> = windows.iter().filter_map(|window| window.parse().ok()).collect();
            taskbar::guard(dock.parse().unwrap_or(0), &windows);
            return Ok(());
        }
        // Saída de emergência, caso a dock e o guardião tenham sido mortos juntos.
        ["--restore-taskbar"] => {
            taskbar::emergency_restore();
            return Ok(());
        }
        [all_folders::MACHINE_ARGUMENT, icon] => {
            std::process::exit(if all_folders::run_machine(icon) { 0 } else { 1 });
        }
        [all_folders::REFRESH_ARGUMENT] => {
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
            all_folders::run_refresh();
            return Ok(());
        }
        _ => {}
    }
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        if arguments.iter().any(|argument| argument == settings::ARGUMENT) {
            return settings::run();
        }
        // O identificador fica aberto até o processo terminar.
        let instance = CreateMutexW(None, false, taskbar::DOCK_MUTEX)?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Aberto de novo: mostra as configurações. Sem soltar o identificador, a janela
            // passaria por uma dock aberta.
            CloseHandle(instance)?;
            return settings::run();
        }
    }
    app::run()
}
