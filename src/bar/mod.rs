//! Barra superior: janela, posição e montagem dos trechos.

mod label;
mod left;
mod status;
mod tray;

pub use status::volume_glyph;

use crate::{
    config::BarConfig,
    platform::{
        appbar::{AppBar, Edge},
        windows as apps,
    },
    ui::{self, Kind, Rect, Ui, View},
};
use std::cell::RefCell;
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::WM_NULL,
    },
};
use windows::core::Result;

pub const HEIGHT: f32 = 28.0;

struct Bar {
    hwnd: HWND,
    appbar: AppBar,
    config: BarConfig,
    /// Há um app em tela cheia.
    hidden: bool,
    visible: bool,
}

thread_local! {
    static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct BarView {
    left: left::Left,
    status: status::Status,
    tray: tray::Tray,
    label: label::Label,
}

impl View for BarView {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let config = config();
        let mut fill = ui.theme.bar;
        fill.a = config.opacity;
        ui.fill(Rect::new(0.0, 0.0, ui.width(), ui.height()), 0.0, fill);
        self.left.ui(ui);
        // Cada trecho recebe onde pode terminar e devolve onde começou.
        let right = self.status.ui(ui, ui.width() - 8.0, &config);
        self.tray.ui(ui, right);
        self.label.ui(ui);
    }
}

fn with_bar<T>(action: impl FnOnce(&mut Bar) -> T) -> Option<T> {
    BAR.with(|bar| bar.try_borrow_mut().ok()?.as_mut().map(action))
}

fn config() -> BarConfig {
    with_bar(|bar| bar.config.clone()).unwrap_or_default()
}

/// Cria a janela, ainda escondida. Ela existe mesmo com a barra desligada, porque recebe os
/// avisos dos serviços e precisa ser conhecida pelo guardião desde o início.
pub fn create(config: &BarConfig) -> Result<HWND> {
    let hwnd = ui::create(Kind::Bar, Box::new(BarView::default()))?;
    // WM_NULL: a dock já recebe os avisos de mudança de espaço e repassa para cá.
    let appbar = AppBar::new(hwnd, Edge::Top, WM_NULL);
    BAR.set(Some(Bar { hwnd, appbar, config: config.clone(), hidden: false, visible: false }));
    Ok(hwnd)
}

/// Retângulo da barra na tela, em pixels, e escala do monitor.
pub fn bounds() -> Option<(RECT, f32)> {
    let hwnd = with_bar(|bar| bar.hwnd)?;
    // Durante o desenho da barra a janela não informa a posição; recalcula.
    ui::bounds(hwnd).or_else(|| with_bar(|bar| bar.geometry().ok())?)
}

impl Bar {
    fn geometry(&mut self) -> Result<(RECT, f32)> {
        unsafe {
            let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(monitor, &mut info).ok()?;
            let (mut dpi, mut dpi_y) = (96, 96);
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y)?;
            let scale = dpi as f32 / 96.0;
            let screen = info.rcMonitor;
            let top = self.appbar.free_position(screen);
            Ok((RECT { top, bottom: top + (HEIGHT * scale).round() as i32, ..screen }, scale))
        }
    }

    /// Atualiza posição e espaço. Devolve a visibilidade, se ela precisa mudar.
    fn update(&mut self) -> Option<bool> {
        if self.config.enabled {
            match self.geometry() {
                Ok((rect, scale)) => {
                    self.appbar.reserve(rect, rect.top, rect.bottom - rect.top);
                    ui::set_bounds(self.hwnd, rect, scale);
                }
                Err(error) => eprintln!("barra superior sem posição: {error}"),
            }
        } else {
            self.appbar.release();
        }
        let visible = self.config.enabled && !self.hidden;
        (visible != std::mem::replace(&mut self.visible, visible)).then_some(visible)
    }
}

/// Aplica `change` e atualiza a janela e a ilha. Mostrar a janela já a desenha, e o desenho lê a
/// configuração: por isso acontece depois de soltar o empréstimo.
fn update(change: impl FnOnce(&mut Bar)) {
    let result = with_bar(|bar| {
        change(bar);
        let changed = bar.update();
        (bar.hwnd, changed, bar.visible && bar.config.island)
    });
    let Some((hwnd, changed, island)) = result else { return };
    if let Some(visible) = changed {
        ui::show(hwnd, visible);
        if !visible {
            label::hide();
        }
    }
    crate::island::follow(ui::bounds(hwnd), island);
}

pub fn check_geometry() {
    update(|_| ());
}

pub fn configure(config: &BarConfig) {
    update(|bar| bar.config = config.clone());
    ui::wake();
}

/// Esconde a barra enquanto houver um app em tela cheia.
pub fn set_hidden(hidden: bool) {
    if hidden {
        crate::popover::close();
    }
    update(|bar| bar.hidden = hidden);
}

pub fn explorer_restarted() {
    update(|bar| bar.appbar.forget());
}

/// Tira de trás da barra as janelas que ficaram com o título sob ela.
pub fn uncover(windows: impl Iterator<Item = HWND>) {
    if with_bar(|bar| bar.visible) == Some(true)
        && let Some((rect, _)) = bounds()
    {
        windows.for_each(|window| apps::uncover(window, rect));
    }
}

/// Devolve o espaço reservado.
pub fn release() {
    with_bar(|bar| bar.appbar.release());
}

/// A janela ativa ou a lista de janelas mudou.
pub fn active_changed() {
    left::active_changed();
    ui::wake();
}

/// Converte uma posição horizontal da barra, em pixels físicos, para a tela.
pub fn screen_x(x: f32) -> i32 {
    bounds().map_or(0, |(rect, _)| rect.left) + x as i32
}
