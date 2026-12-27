//! Etiqueta com o nome do ícone sob o mouse, em uma janela própria logo abaixo da barra.

use crate::{
    popover,
    ui::{self, Align, Kind, Rect, Style, Ui, View},
};
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};
use windows::Win32::Foundation::{HWND, RECT};

/// Tempo parado sobre um ícone até o nome aparecer.
const DELAY: Duration = Duration::from_millis(350);
/// Indo de um ícone a outro neste prazo, o nome seguinte aparece na hora.
const GRACE: Duration = Duration::from_millis(400);
const HEIGHT: f32 = 24.0;
const PADDING: f32 = 10.0;
const MAX_TEXT: f32 = 320.0;
/// Distância até a barra e até as bordas da tela.
const GAP: f32 = 5.0;

/// O ícone sob o mouse neste quadro.
#[derive(Debug, Clone, PartialEq)]
struct Hover {
    /// Distingue os ícones mesmo quando o texto deles muda.
    id: (&'static str, u64),
    text: String,
    center: f32,
    pressed: bool,
}

thread_local! {
    static HOVER: RefCell<Option<Hover>> = const { RefCell::new(None) };
    static TEXT: RefCell<String> = const { RefCell::new(String::new()) };
    /// A janela, uma só para todas as barras, e a barra que a mostra agora.
    static WINDOW: Cell<Option<(isize, Option<usize>)>> = const { Cell::new(None) };
}

/// Dá nome ao ícone desenhado em `area`.
pub fn name(ui: &Ui<'_>, area: Rect, text: &'static str) {
    offer(ui, area, (text, 0), text);
}

/// Dá nome a um ícone da bandeja. Só a primeira linha: as outras trazem detalhes do programa.
pub fn tray(ui: &Ui<'_>, area: Rect, id: u64, tooltip: &str) {
    offer(ui, area, ("bandeja", id), first_line(tooltip));
}

fn first_line(text: &str) -> &str {
    text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default()
}

fn offer(ui: &Ui<'_>, area: Rect, id: (&'static str, u64), text: &str) {
    if ui.hovered(area) && !text.is_empty() {
        let pressed = ui.held(area) || ui.clicked(area) || ui.right_clicked(area);
        let hover = Hover { id, text: text.to_owned(), center: area.x + area.w / 2.0, pressed };
        HOVER.set(Some(hover));
    }
}

/// Decide quando o nome aparece. Não chama o Windows.
#[derive(Default)]
struct Timing {
    current: Option<(&'static str, u64)>,
    since: Option<Instant>,
    /// Clicado: o nome só volta depois que o mouse sai do ícone.
    dismissed: bool,
    last_shown: Option<Instant>,
}

impl Timing {
    /// Informa se o nome aparece e, se não, quanto falta para isso.
    fn update(&mut self, hover: Option<&Hover>, now: Instant) -> (bool, Option<Duration>) {
        let id = hover.map(|hover| hover.id);
        if id != self.current {
            let recent = self.last_shown.is_some_and(|at| now < at + GRACE);
            self.since = Some(if recent { now.checked_sub(DELAY).unwrap_or(now) } else { now });
            (self.current, self.dismissed) = (id, false);
        }
        let (Some(hover), Some(since)) = (hover, self.since) else { return (false, None) };
        self.dismissed |= hover.pressed;
        if self.dismissed {
            self.last_shown = None;
            return (false, None);
        }
        let left = (since + DELAY).saturating_duration_since(now);
        if !left.is_zero() {
            return (false, Some(left));
        }
        self.last_shown = Some(now);
        (true, None)
    }
}

#[derive(Default)]
pub struct Label {
    timing: Timing,
    /// O que está na tela: texto e centro, em pixels.
    placed: Option<(String, i32)>,
}

impl Label {
    /// Chamada no fim do desenho da barra, depois que os trechos deram nome aos ícones.
    pub fn ui(&mut self, ui: &mut Ui<'_>, bar: usize) {
        let hover = HOVER.take().filter(|_| !popover::any_open());
        let (visible, wait) = self.timing.update(hover.as_ref(), Instant::now());
        if let Some(wait) = wait {
            // O temporizador do Windows pode chegar um pouco antes.
            ui.wake_in(wait + Duration::from_millis(5));
        }
        let Some(hover) = hover.filter(|_| visible) else {
            self.placed = None;
            return hide(bar);
        };
        let place = (hover.text, (hover.center * ui.scale()) as i32);
        if self.placed.as_ref() == Some(&place) && is_shown(bar) {
            return;
        }
        let width = ui.measure(&place.0, ui.style(12.0), MAX_TEXT).0.ceil().min(MAX_TEXT) + 2.0 * PADDING;
        show(bar, &place.0, place.1, width);
        self.placed = Some(place);
    }
}

fn is_shown(bar: usize) -> bool {
    WINDOW.get().is_some_and(|(_, shown_by)| shown_by == Some(bar))
}

fn show(bar: usize, text: &str, center: i32, width: f32) {
    let Some((rect, scale)) = super::bounds(bar) else { return };
    let window = match WINDOW.get() {
        Some((window, _)) => HWND(window as _),
        None => match ui::create(Kind::Overlay, Box::new(Pill)) {
            Ok(window) => window,
            Err(error) => return eprintln!("etiqueta não criada: {error}"),
        },
    };
    TEXT.set(text.to_owned());
    ui::set_bounds(window, place(rect, center, width, scale), scale);
    ui::show(window, true);
    WINDOW.set(Some((window.0 as isize, Some(bar))));
}

/// Esconde a etiqueta, se for desta barra: as outras redesenham sem mouse e não podem apagá-la.
/// A barra também chama ao sumir, porque deixa de ser desenhada.
pub fn hide(bar: usize) {
    if let Some((window, _)) = WINDOW.get().filter(|_| is_shown(bar)) {
        WINDOW.set(Some((window, None)));
        ui::show(HWND(window as _), false);
    }
}

/// Sob a barra, centrada no ícone, sem passar das bordas da tela.
fn place(bar: RECT, center: i32, width: f32, scale: f32) -> RECT {
    let pixels = |value: f32| (value * scale).round() as i32;
    let (width, gap) = (pixels(width), pixels(GAP));
    let left = (bar.left + center - width / 2).min(bar.right - gap - width).max(bar.left + gap);
    let top = bar.bottom + gap;
    RECT { left, top, right: left + width, bottom: top + pixels(HEIGHT) }
}

struct Pill;

impl View for Pill {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        TEXT.with_borrow(|text| draw(ui, text));
    }
}

fn draw(ui: &Ui<'_>, text: &str) {
    let area = Rect::new(0.0, 0.0, ui.width(), ui.height());
    ui.fill(area, 7.0, ui.theme.panel);
    ui.stroke(area.inset(0.5), 6.5, 1.0, ui.theme.border);
    // Folga de 1 pixel: a largura arredondada da janela pode ser menor que a do texto.
    let line = Rect::new(PADDING - 1.0, 0.0, area.w - 2.0 * PADDING + 2.0, area.h);
    ui.text(line, text, Style { align: Align::Center, ..ui.style(12.0) });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Input, snapshot};

    fn over(id: u64, pressed: bool) -> Hover {
        Hover { id: ("teste", id), text: "Som".into(), center: 0.0, pressed }
    }

    #[test]
    fn name_waits_then_follows_the_mouse() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut timing = Timing::default();
        assert_eq!(timing.update(None, at(0)), (false, None));
        assert_eq!(timing.update(Some(&over(1, false)), at(0)), (false, Some(DELAY)));
        assert_eq!(timing.update(Some(&over(1, false)), at(350)), (true, None));
        // Passou pelo vão entre dois ícones: o seguinte aparece na hora.
        assert_eq!(timing.update(None, at(400)), (false, None));
        assert_eq!(timing.update(Some(&over(2, false)), at(450)), (true, None));
        // Depois de um tempo fora, espera de novo.
        assert_eq!(timing.update(None, at(500)), (false, None));
        assert_eq!(timing.update(Some(&over(2, false)), at(2000)), (false, Some(DELAY)));
    }

    #[test]
    fn click_hides_until_the_mouse_leaves() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut timing = Timing::default();
        timing.update(Some(&over(1, false)), at(0));
        assert!(timing.update(Some(&over(1, false)), at(400)).0);
        assert_eq!(timing.update(Some(&over(1, true)), at(450)), (false, None));
        assert_eq!(timing.update(Some(&over(1, false)), at(5000)), (false, None));
        assert_eq!(timing.update(Some(&over(2, false)), at(5100)), (false, Some(DELAY)));
    }

    #[test]
    fn stays_inside_the_screen() {
        let bar = RECT { left: 100, top: 0, right: 1100, bottom: 28 };
        let middle = place(bar, 500, 80.0, 1.0);
        assert_eq!((middle.left, middle.top, middle.right, middle.bottom), (560, 33, 640, 57));
        assert_eq!(place(bar, 990, 80.0, 1.0).right, 1095);
        assert_eq!(place(bar, 5, 80.0, 1.0).left, 105);
        assert_eq!(place(bar, 500, 80.0, 1.5).bottom, 28 + 8 + 36);
    }

    #[test]
    fn tray_uses_the_first_line() {
        assert_eq!(first_line("\r\n OneDrive \r\nAtualizado"), "OneDrive");
        assert_eq!(first_line(" \n"), "");
    }

    /// Só o ícone sob o mouse oferece o nome.
    #[test]
    fn only_the_hovered_icon_is_named() {
        struct Icons(Option<Hover>);
        impl View for Icons {
            fn ui(&mut self, ui: &mut Ui<'_>) {
                name(ui, Rect::new(0.0, 0.0, 20.0, 20.0), "Som");
                tray(ui, Rect::new(20.0, 0.0, 20.0, 20.0), 7, "Steam\nOnline");
                self.0 = HOVER.take().or(self.0.take());
            }
        }
        let folder = std::path::Path::new("target/snapshots");
        std::fs::create_dir_all(folder).unwrap();
        let path = folder.join("etiqueta-teste.png");
        let mut view = Icons(None);
        let cursor = Some((30.0, 10.0));
        let click = Input { cursor, right_released: true, ..Default::default() };
        snapshot(&mut view, (60.0, 20.0), true, &[click], &path);
        let expected = Hover { id: ("bandeja", 7), text: "Steam".into(), center: 30.0, pressed: true };
        assert_eq!(view.0, Some(expected));
        std::fs::remove_file(path).unwrap();
    }

    /// Grava `target/snapshots/etiqueta-*.png` para conferência visual.
    #[test]
    fn pill() {
        struct Sample;
        impl View for Sample {
            fn ui(&mut self, ui: &mut Ui<'_>) {
                draw(ui, "Central de Controle");
            }
        }
        let folder = std::path::Path::new("target/snapshots");
        std::fs::create_dir_all(folder).unwrap();
        for (theme, dark) in [("dark", true), ("light", false)] {
            snapshot(&mut Sample, (132.0, HEIGHT), dark, &[], &folder.join(format!("etiqueta-{theme}.png")));
        }
    }
}
