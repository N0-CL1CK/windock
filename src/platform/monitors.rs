//! Monitores ligados.

use windows::Win32::{
    Foundation::{LPARAM, RECT},
    Graphics::Gdi::*,
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::MONITORINFOF_PRIMARY,
    },
};
use windows::core::BOOL;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Monitor {
    pub handle: HMONITOR,
    pub screen: RECT,
    /// 1 em 100%.
    pub scale: f32,
}

/// O principal vem primeiro; os outros, da esquerda para a direita e de cima para baixo.
pub fn list() -> Vec<Monitor> {
    unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<HMONITOR>) };
        out.push(monitor);
        true.into()
    }
    let mut handles: Vec<HMONITOR> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&raw mut handles as isize)) };
    let mut found: Vec<(bool, Monitor)> = handles.into_iter().filter_map(read).collect();
    found.sort_by_key(|&(primary, monitor)| order(primary, monitor.screen));
    found.into_iter().map(|(_, monitor)| monitor).collect()
}

fn read(handle: HMONITOR) -> Option<(bool, Monitor)> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut dpi, mut dpi_y) = (96, 96);
    unsafe {
        GetMonitorInfoW(handle, &mut info).ok().ok()?;
        GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y).ok()?;
    }
    let primary = info.dwFlags & MONITORINFOF_PRIMARY != 0;
    Some((primary, Monitor { handle, screen: info.rcMonitor, scale: dpi as f32 / 96.0 }))
}

fn order(primary: bool, screen: RECT) -> (bool, i32, i32) {
    (!primary, screen.left, screen.top)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_comes_first() {
        let at = |left, top| RECT { left, top, right: left + 100, bottom: top + 100 };
        let mut screens =
            [(false, at(100, 0)), (true, at(0, 0)), (false, at(-100, 50)), (false, at(-100, 0))];
        screens.sort_by_key(|&(primary, screen)| order(primary, screen));
        let lefts = screens.map(|(_, screen)| (screen.left, screen.top));
        assert_eq!(lefts, [(0, 0), (-100, 0), (-100, 50), (100, 0)]);
    }
}
