//! Painéis que descem da barra superior. Só um fica aberto por vez.

pub mod calendar;
pub mod control_center;
pub mod network;
pub mod notifications;
pub mod sound;
pub mod system_menu;

use crate::ui::{self, Kind, Rect, Ui, View};
use std::cell::Cell;
use windows::Win32::Foundation::{HWND, RECT};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Panel {
    System,
    Calendar,
    Control,
    Notifications,
    Sound,
    Network,
    DockMenu,
}

/// Distância entre a barra e o painel, e entre o painel e a borda da tela.
const GAP: f32 = 6.0;

thread_local! {
    static OPEN: Cell<Option<Open>> = const { Cell::new(None) };
}

#[derive(Clone, Copy)]
struct Open {
    panel: Panel,
    window: isize,
    /// Barra de onde ele desceu.
    bar: Option<usize>,
}

/// Avisa quando o painel fecha sozinho.
struct Tracked {
    view: Box<dyn View>,
}

impl View for Tracked {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.view.ui(ui);
    }

    fn closed(&mut self, hwnd: HWND) {
        self.view.closed(hwnd);
        // Outro painel pode já ter tomado o lugar deste.
        if OPEN.get().is_some_and(|open| open.window == hwnd.0 as isize) {
            OPEN.set(None);
        }
        ui::wake();
    }
}

pub fn is_open(panel: Panel) -> bool {
    OPEN.get().is_some_and(|open| open.panel == panel)
}

/// O painel aberto por esta barra.
pub fn open_on(bar: usize) -> Option<Panel> {
    OPEN.get().filter(|open| open.bar == Some(bar)).map(|open| open.panel)
}

pub fn any_open() -> bool {
    OPEN.get().is_some()
}

pub fn close() {
    close_to(HWND::default());
}

/// Fecha e passa o foco para `next`.
pub fn close_to(next: HWND) {
    if let Some(open) = OPEN.take() {
        ui::close_to(HWND(open.window as _), next);
    }
}

/// Abre um painel em `rect`, em pixels da tela, no lugar do que estiver aberto.
pub fn open(panel: Panel, view: Box<dyn View>, rect: RECT, scale: f32) -> Option<HWND> {
    open_from(None, panel, view, rect, scale)
}

fn open_from(bar: Option<usize>, panel: Panel, view: Box<dyn View>, rect: RECT, scale: f32) -> Option<HWND> {
    close();
    let hwnd = ui::create(Kind::Popover, Box::new(Tracked { view })).ok()?;
    ui::set_bounds(hwnd, rect, scale);
    OPEN.set(Some(Open { panel, window: hwnd.0 as isize, bar }));
    ui::show(hwnd, true);
    ui::activate(hwnd);
    Some(hwnd)
}

/// Abre o painel sob a barra, centrado em `x` (pixels da tela), ou o fecha se já estiver aberto
/// nela. Aberto em outra barra, ele muda para esta.
pub fn toggle(panel: Panel, bar: usize, x: i32) {
    let was_open = open_on(bar) == Some(panel);
    close();
    let Some((area, scale)) = crate::bar::bounds(bar).filter(|_| !was_open) else { return };
    let (view, width): (Box<dyn View>, f32) = match panel {
        Panel::System => (Box::new(system_menu::SystemMenu::default()), system_menu::WIDTH),
        Panel::Calendar => (Box::new(calendar::Calendar::default()), calendar::WIDTH),
        Panel::Control => (Box::new(control_center::ControlCenter), control_center::WIDTH),
        Panel::Notifications => (Box::new(notifications::Notifications::default()), notifications::WIDTH),
        Panel::Sound => (Box::new(sound::Sound), sound::WIDTH),
        Panel::Network => (Box::new(network::Network), network::WIDTH),
        // Abre pela dock, com `open`.
        Panel::DockMenu => return,
    };
    let (width, gap) = ((width * scale) as i32, (GAP * scale) as i32);
    let left = (x - width / 2).min(area.right - gap - width).max(area.left + gap);
    let top = area.bottom + gap;
    // A altura é provisória: o conteúdo informa a dele no primeiro desenho.
    open_from(Some(bar), panel, view, RECT { left, top, right: left + width, bottom: top + 100 }, scale);
}

/// Linhas no fim de um painel que levam às configurações do Windows. Devolve a escolhida e
/// ajusta a altura do painel.
fn links(ui: &mut Ui<'_>, y: f32, width: f32, links: &[(&str, &'static str)]) -> Option<&'static str> {
    let mut chosen = None;
    let mut y = y;
    for (text, target) in links {
        if ui.menu_item(Rect::new(6.0, y, width - 12.0, 24.0), text) {
            chosen = Some(*target);
        }
        y += 24.0;
    }
    ui.set_height(y + 8.0);
    chosen
}
