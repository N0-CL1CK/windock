//! Componentes prontos.

use super::{Align, Rect, Style, Ui, color};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

/// Altura do topo de uma janela comum. O conteúdo começa abaixo dela.
pub const TITLE_BAR: f32 = 36.0;
/// Largura do canto do topo que tem os botões; o resto arrasta a janela.
pub(super) const TITLE_BUTTONS: f32 = 56.0;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum TitleButton {
    Close,
    Minimize,
}

impl Ui<'_> {
    /// Área clicável com realce sob o cursor. O conteúdo é desenhado por quem chama.
    pub fn hot(&self, rect: Rect, radius: f32) -> bool {
        if self.hovered(rect) || self.held(rect) {
            self.fill(rect, radius, self.theme.hover);
        }
        self.clicked(rect)
    }

    /// Linha de menu: texto à esquerda e realce azul sob o cursor.
    pub fn menu_item(&self, rect: Rect, text: &str) -> bool {
        let hovered = self.hovered(rect);
        if hovered {
            self.fill(rect, 5.0, self.theme.accent);
        }
        let fill = if hovered { self.theme.on_accent } else { self.theme.text };
        let inner = Rect::new(rect.x + 10.0, rect.y, rect.w - 20.0, rect.h);
        self.text(inner, text, Style { color: fill, ..self.style(13.0) });
        self.clicked(rect)
    }

    pub fn button(&self, rect: Rect, text: &str) -> bool {
        self.fill(rect, 6.0, self.theme.card);
        let clicked = self.hot(rect, 6.0);
        self.text(rect, text, Style { align: Align::Center, ..self.style(13.0) });
        clicked
    }

    /// Botão redondo com símbolo, azul quando ligado.
    pub fn round_toggle(&self, rect: Rect, glyph: char, on: bool) -> bool {
        let radius = rect.h / 2.0;
        self.fill(rect, radius, if on { self.theme.accent } else { self.theme.card });
        let clicked = self.hot(rect, radius);
        let fill = if on { self.theme.on_accent } else { self.theme.text };
        self.glyph(rect, glyph, rect.h * 0.5, fill);
        clicked
    }

    /// Controle deslizante de 0 a 1 com símbolo dentro. Devolve o novo valor enquanto é arrastado.
    pub fn slider(&self, rect: Rect, glyph: char, value: f32) -> Option<f32> {
        let radius = rect.h / 2.0;
        let travel = rect.w - rect.h;
        let new = match self.cursor() {
            Some((x, _)) if self.held(rect) || self.clicked(rect) => {
                Some(((x - rect.x - radius) / travel).clamp(0.0, 1.0))
            }
            _ => None,
        };
        let value = new.unwrap_or(value).clamp(0.0, 1.0);
        self.fill(rect, radius, self.theme.hover);
        self.stroke(rect, radius, 1.0, self.theme.border);
        let filled = Rect { w: rect.h + travel * value, ..rect };
        self.fill(filled, radius, color(1.0, 1.0, 1.0, if self.theme.dark { 0.9 } else { 1.0 }));
        if !self.theme.dark {
            // Branco sobre claro: o contorno mostra até onde vai.
            self.stroke(filled.inset(0.5), radius - 0.5, 1.0, self.theme.border);
        }
        let icon = Rect { w: rect.h, ..rect };
        self.glyph(icon, glyph, rect.h * 0.55, color(0.25, 0.25, 0.28, 1.0));
        new
    }

    /// Chave de ligar e desligar. Quem chama trata o clique, que costuma valer na linha inteira.
    pub fn switch(&self, rect: Rect, on: bool, enabled: bool) {
        let radius = rect.h / 2.0;
        let fade = |c: D2D1_COLOR_F| D2D1_COLOR_F { a: if enabled { c.a } else { c.a * 0.4 }, ..c };
        self.fill(rect, radius, fade(if on { self.theme.accent } else { self.theme.border }));
        let knob = Rect::new(if on { rect.right() - rect.h } else { rect.x }, rect.y, rect.h, rect.h);
        self.fill(knob.inset(2.0), radius - 2.0, fade(color(1.0, 1.0, 1.0, 1.0)));
    }

    /// Linha fina com um botão, de 0 a 1. Devolve o novo valor enquanto é arrastada.
    pub fn track(&self, rect: Rect, value: f32, enabled: bool) -> Option<f32> {
        let radius = rect.h / 2.0;
        let travel = rect.w - rect.h;
        let new = match self.cursor() {
            Some((x, _)) if enabled && (self.held(rect) || self.clicked(rect)) => {
                Some(((x - rect.x - radius) / travel).clamp(0.0, 1.0))
            }
            _ => None,
        };
        let value = new.unwrap_or(value).clamp(0.0, 1.0);
        let fade = |c: D2D1_COLOR_F| D2D1_COLOR_F { a: if enabled { c.a } else { c.a * 0.4 }, ..c };
        let line = Rect::new(rect.x, rect.y + radius - 2.0, rect.w, 4.0);
        self.fill(line, 2.0, fade(self.theme.border));
        self.fill(Rect { w: radius + travel * value, ..line }, 2.0, fade(self.theme.accent));
        let knob = Rect::new(rect.x + travel * value, rect.y, rect.h, rect.h);
        self.fill(knob, radius, self.theme.panel);
        self.fill(knob, radius, fade(color(1.0, 1.0, 1.0, 1.0)));
        self.stroke(knob.inset(0.5), radius - 0.5, 1.0, self.theme.border);
        new
    }

    /// Abas lado a lado. Devolve a clicada.
    pub fn tabs(&self, rect: Rect, names: &[&str], selected: usize) -> Option<usize> {
        self.fill(rect, 7.0, self.theme.hover);
        let width = (rect.w - 4.0) / names.len() as f32;
        let mut clicked = None;
        for (index, name) in names.iter().enumerate() {
            let tab = Rect::new(rect.x + 2.0 + width * index as f32, rect.y + 2.0, width, rect.h - 4.0);
            let chosen = index == selected;
            if chosen {
                self.fill(tab, 5.0, self.theme.accent);
            } else if self.hot(tab, 5.0) {
                clicked = Some(index);
            }
            let fill = if chosen { self.theme.on_accent } else { self.theme.text };
            self.text(tab, name, Style { align: Align::Center, color: fill, ..self.style(13.0) });
        }
        clicked
    }

    /// Topo de uma janela comum, com os botões do macOS.
    pub(super) fn title_bar(&self, title: &str) -> Option<TitleButton> {
        let bar = Rect::new(0.0, 0.0, self.width(), TITLE_BAR);
        self.text(bar, title, Style { weight: 600, align: Align::Center, ..self.style(13.0) });
        let buttons = Rect::new(0.0, 0.0, TITLE_BUTTONS, TITLE_BAR);
        let mut pressed = None;
        for (x, fill, glyph, button) in [
            (14.0, color(1.0, 0.37, 0.34, 1.0), '\u{E8BB}', TitleButton::Close),
            (34.0, color(1.0, 0.74, 0.18, 1.0), '\u{E921}', TitleButton::Minimize),
        ] {
            let area = Rect::new(x, (TITLE_BAR - 12.0) / 2.0, 12.0, 12.0);
            self.fill(area, 6.0, fill);
            if self.hovered(buttons) {
                self.glyph(area, glyph, 6.0, color(0.0, 0.0, 0.0, 0.7));
            }
            if self.clicked(area.inset(-4.0)) {
                pressed = Some(button);
            }
        }
        pressed
    }

    pub fn separator(&self, x: f32, y: f32, width: f32) {
        self.fill(Rect::new(x, y, width, 1.0), 0.0, self.theme.border);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Input, View, snapshot};

    struct Gallery {
        level: f32,
        on: bool,
    }

    impl View for Gallery {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.menu_item(Rect::new(8.0, 8.0, 284.0, 24.0), "Item de menu");
            ui.button(Rect::new(8.0, 40.0, 100.0, 26.0), "Botão");
            if ui.round_toggle(Rect::new(120.0, 38.0, 30.0, 30.0), '\u{E701}', self.on) {
                self.on = !self.on;
            }
            if let Some(level) = ui.slider(Rect::new(8.0, 80.0, 284.0, 24.0), '\u{E767}', self.level) {
                self.level = level;
            }
            ui.separator(8.0, 114.0, 284.0);
            let long = "Texto comprido demais para caber na linha termina em reticências";
            ui.text(Rect::new(8.0, 120.0, 284.0, 20.0), long, ui.style(13.0));
            ui.set_height(150.0);
        }
    }

    /// Grava `target/snapshots/widgets-*.png` para conferência visual.
    #[test]
    fn gallery() {
        let folder = std::path::Path::new("target/snapshots");
        std::fs::create_dir_all(folder).unwrap();
        for dark in [true, false] {
            let mut view = Gallery { level: 0.2, on: false };
            let click = |x: f32, y: f32| Input {
                cursor: Some((x, y)),
                press: Some((x, y)),
                released: true,
                ..Default::default()
            };
            let hover = Input { cursor: Some((50.0, 20.0)), ..Default::default() };
            let events = [click(135.0, 53.0), click(150.0, 92.0), hover];
            let path = folder.join(format!("widgets-{}.png", if dark { "dark" } else { "light" }));
            assert_eq!(snapshot(&mut view, (300.0, 150.0), dark, &events, &path), 150.0);
            assert!(view.on);
            assert!((view.level - 0.5).abs() < 0.01);
        }
    }
}
