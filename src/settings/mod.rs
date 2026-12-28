//! Janela de configurações. Roda em um processo próprio, só enquanto está aberta, e conversa com a
//! dock apenas pelo arquivo de configuração.

mod view;

use crate::{
    app, config,
    platform::{appearance, windows as apps},
    render,
    ui::{self, Kind},
};
use std::{
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};
use view::Settings;
use windows::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::*,
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::*,
    },
};
use windows::core::{HSTRING, Result, w};

pub const ARGUMENT: &str = "--settings";
const TITLE: &str = "Configurações";

/// O arquivo mudou desde a última leitura.
static CHANGED: AtomicBool = AtomicBool::new(false);

/// Abre a janela, em outro processo.
pub fn open() {
    let child = std::env::current_exe().and_then(|exe| Command::new(exe).arg(ARGUMENT).spawn());
    match child {
        // Sem isto a janela poderia abrir atrás das outras.
        Ok(child) => drop(unsafe { AllowSetForegroundWindow(child.id()) }),
        Err(error) => eprintln!("configurações não abertas: {error}"),
    }
}

/// Mostra a janela e espera ela fechar. Se já houver uma aberta, só a traz para frente.
pub fn run() -> Result<()> {
    if let Ok(existing) = unsafe { FindWindowW(w!("MacosGuiPanel"), &HSTRING::from(TITLE)) } {
        apps::focus(existing);
        return Ok(());
    }
    appearance::start();
    let hwnd = ui::create(Kind::Window(TITLE), Box::new(Settings::open()))?;
    config::watch(config::folder(), false, || {
        CHANGED.store(true, Ordering::Relaxed);
        ui::post_wake();
    });
    let (rect, scale) = placement();
    ui::set_bounds(hwnd, rect, scale);
    ui::show(hwnd, true);
    let _ = unsafe { SetForegroundWindow(hwnd) };
    app::message_loop();
    ui::shutdown();
    render::shutdown();
    Ok(())
}

/// Centro do monitor em que está o mouse, considerando a aba mais alta.
fn placement() -> (RECT, f32) {
    unsafe {
        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        let scale = dpi as f32 / 96.0;
        let (width, height) = ((view::WIDTH * scale) as i32, (view::MAX_HEIGHT * scale) as i32);
        let area = info.rcWork;
        let left = (area.left + area.right - width) / 2;
        let top = ((area.top + area.bottom - height) / 2).max(area.top);
        (RECT { left, top, right: left + width, bottom: top + height }, scale)
    }
}
