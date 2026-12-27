//! Barra superior: uma janela por monitor, posição e montagem dos trechos.

mod label;
mod left;
mod status;
mod tray;

pub use status::volume_glyph;

use crate::{
    config::BarConfig,
    platform::{
        appbar::{AppBar, Edge},
        monitors::{self, Monitor},
        toast, windows as apps,
    },
    popover::{self, Panel},
    ui::{self, Kind, Rect, Ui, View},
};
use std::cell::RefCell;
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::WM_NULL};
use windows::core::Result;

pub const HEIGHT: f32 = 28.0;

/// A barra de um monitor. Fora deste módulo ela é conhecida pelo número: 0 é a do principal.
struct Bar {
    hwnd: HWND,
    appbar: AppBar,
    /// `None` com o monitor desligado: a janela fica guardada para quando ele voltar.
    monitor: Option<Monitor>,
    rect: RECT,
    /// Há um app em tela cheia neste monitor.
    hidden: bool,
    visible: bool,
}

struct Bars {
    config: BarConfig,
    list: Vec<Bar>,
}

thread_local! {
    static BARS: RefCell<Option<Bars>> = const { RefCell::new(None) };
}

struct BarView {
    bar: usize,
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
        self.left.ui(ui, self.bar);
        // Cada trecho recebe onde pode terminar e devolve onde começou.
        let right = self.status.ui(ui, self.bar, ui.width() - 8.0, &config);
        self.tray.ui(ui, right);
        self.label.ui(ui, self.bar);
    }
}

fn with_bars<T>(action: impl FnOnce(&mut Bars) -> T) -> Option<T> {
    BARS.with(|bars| bars.try_borrow_mut().ok()?.as_mut().map(action))
}

fn config() -> BarConfig {
    with_bars(|bars| bars.config.clone()).unwrap_or_default()
}

/// Cria as janelas, ainda escondidas. Elas existem mesmo com a barra desligada, porque a primeira
/// recebe os avisos dos serviços e o guardião precisa conhecê-las desde o início.
pub fn create(config: &BarConfig) -> Result<()> {
    BARS.set(Some(Bars { config: config.clone(), list: Vec::new() }));
    add_windows(monitors::list().len().max(1))
}

/// Completa até `count` janelas. Nenhuma é destruída: um monitor que volta reusa a que sobrou.
fn add_windows(count: usize) -> Result<()> {
    for bar in windows().len()..count {
        let view = BarView {
            bar,
            left: Default::default(),
            status: Default::default(),
            tray: Default::default(),
            label: Default::default(),
        };
        let hwnd = ui::create(Kind::Bar, Box::new(view))?;
        // WM_NULL: a dock já recebe os avisos de mudança de espaço e repassa para cá.
        let appbar = AppBar::new(hwnd, Edge::Top, WM_NULL);
        let rect = RECT::default();
        with_bars(|bars| {
            bars.list.push(Bar { hwnd, appbar, monitor: None, rect, hidden: false, visible: false })
        });
    }
    Ok(())
}

/// As janelas que podem reservar espaço na tela.
pub fn windows() -> Vec<HWND> {
    with_bars(|bars| bars.list.iter().map(|bar| bar.hwnd).collect()).unwrap_or_default()
}

/// Retângulo da barra na tela, em pixels, e escala do monitor.
pub fn bounds(bar: usize) -> Option<(RECT, f32)> {
    with_bars(|bars| bars.list.get(bar).and_then(|bar| Some((bar.rect, bar.monitor?.scale))))?
}

impl Bar {
    /// Atualiza posição e espaço. Devolve a visibilidade, se ela precisa mudar.
    fn update(&mut self, monitor: Option<Monitor>, enabled: bool) -> Option<bool> {
        self.monitor = monitor;
        self.hidden = monitor.is_some_and(|monitor| apps::fullscreen_on(monitor.handle));
        if let Some(Monitor { screen, scale, .. }) = monitor.filter(|_| enabled) {
            let top = self.appbar.free_position(screen);
            let height = (HEIGHT * scale).round() as i32;
            self.rect = RECT { top, bottom: top + height, ..screen };
            self.appbar.reserve(screen, top, height);
            ui::set_bounds(self.hwnd, self.rect, scale);
        } else {
            self.appbar.release();
        }
        let visible = enabled && monitor.is_some() && !self.hidden;
        (visible != std::mem::replace(&mut self.visible, visible)).then_some(visible)
    }
}

/// Põe uma barra em cada monitor ligado e atualiza as ilhas. Mostrar a janela já a desenha, e o
/// desenho lê a configuração: por isso acontece depois de soltar o empréstimo.
pub fn check_geometry() {
    let monitors = monitors::list();
    if let Err(error) = add_windows(monitors.len()) {
        eprintln!("barra superior não criada: {error}");
    }
    let updated = with_bars(|bars| {
        let Bars { config, list } = bars;
        let update = |(index, bar): (usize, &mut Bar)| {
            let changed = bar.update(monitors.get(index).copied(), config.enabled);
            (bar.hwnd, changed, bar.visible && config.island)
        };
        list.iter_mut().enumerate().map(update).collect::<Vec<_>>()
    });
    let updated = updated.unwrap_or_default();
    toast::set_hidden(updated.iter().any(|&(_, _, island)| island));
    for (bar, (hwnd, changed, island)) in updated.into_iter().enumerate() {
        if let Some(visible) = changed {
            if !visible {
                popover::close();
                label::hide(bar);
            }
            ui::show(hwnd, visible);
        }
        crate::island::follow(bar, bounds(bar), island);
    }
}

pub fn configure(config: &BarConfig) {
    with_bars(|bars| bars.config = config.clone());
    check_geometry();
    ui::wake();
}

/// Esconde cada barra enquanto houver um app em tela cheia no monitor dela.
pub fn check_fullscreen() {
    let changed = with_bars(|bars| {
        bars.list
            .iter()
            .any(|bar| bar.monitor.is_some_and(|monitor| apps::fullscreen_on(monitor.handle) != bar.hidden))
    });
    if changed == Some(true) {
        check_geometry();
    }
}

pub fn explorer_restarted() {
    with_bars(|bars| bars.list.iter_mut().for_each(|bar| bar.appbar.forget()));
    check_geometry();
}

/// Tira de trás das barras as janelas que ficaram com o título sob elas.
pub fn uncover(windows: impl Iterator<Item = HWND>) {
    let visible = |bar: &Bar| bar.monitor.filter(|_| bar.visible).map(|monitor| (bar.rect, monitor));
    let bars: Vec<(RECT, Monitor)> =
        with_bars(|bars| bars.list.iter().filter_map(visible).collect()).unwrap_or_default();
    for window in windows {
        bars.iter().for_each(|(bar, monitor)| apps::uncover(window, *bar, monitor));
    }
}

/// Devolve o espaço reservado.
pub fn release() {
    with_bars(|bars| bars.list.iter_mut().for_each(|bar| bar.appbar.release()));
}

/// A janela ativa ou a lista de janelas mudou.
pub fn active_changed() {
    left::active_changed();
    ui::wake();
}

/// Abre ou fecha um painel sob a barra, centrado em `x`, em pixels a partir da borda dela.
fn toggle_panel(bar: usize, panel: Panel, x: f32) {
    let left = bounds(bar).map_or(0, |(rect, _)| rect.left);
    popover::toggle(panel, bar, left + x as i32);
}
