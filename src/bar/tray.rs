//! Ícones da bandeja do Windows dentro da barra.

use super::label;
use crate::{
    platform::tray::{self, Button, TrayIcon},
    ui::{Rect, Ui},
};

/// Ícones à vista antes de recolher o resto.
const LIMIT: usize = 8;
const SLOT: f32 = 24.0;
const ICON: f32 = 16.0;
/// Espaço até o trecho seguinte, à esquerda.
const GAP: f32 = 8.0;

#[derive(Default)]
pub struct Tray {
    expanded: bool,
    hovered: bool,
}

/// Quantos ícones aparecem e se há botão para o resto.
/// Um botão para esconder um único ícone não pouparia espaço.
fn visible(total: usize, expanded: bool) -> (usize, bool) {
    let overflow = total > LIMIT + 1;
    (if overflow && !expanded { LIMIT } else { total }, overflow)
}

impl Tray {
    /// Desenha da direita para a esquerda a partir de `right` e devolve onde começou.
    pub fn ui(&mut self, ui: &mut Ui<'_>, right: f32) -> f32 {
        let (start, clicked) = self.draw(ui, right, &tray::state());
        let hovered = ui.hovered(Rect::new(start, 0.0, right - start, ui.height()));
        // Trocas de imagem não geram aviso: confere quando o mouse chega aos ícones.
        if hovered && !std::mem::replace(&mut self.hovered, hovered) {
            tray::refresh();
        }
        self.hovered = hovered;
        if let Some((id, button)) = clicked {
            tray::click(id, button);
        }
        start
    }

    /// Só desenha: devolve também o clique a repassar.
    fn draw(&mut self, ui: &mut Ui<'_>, right: f32, icons: &[TrayIcon]) -> (f32, Option<(u64, Button)>) {
        if icons.is_empty() {
            return (right, None);
        }
        let (shown, overflow) = visible(icons.len(), self.expanded);
        let slot = |x: f32, height: f32| Rect::new(x - SLOT, 3.0, SLOT, height - 6.0);
        let mut x = right;
        let mut clicked = None;
        // Os últimos da lista são os que o Windows deixa sempre à vista, junto do relógio.
        for icon in icons.iter().rev().take(shown) {
            let area = slot(x, ui.height());
            x = area.x;
            if ui.hot(area, 5.0) {
                clicked = Some((icon.id, Button::Left));
            }
            label::tray(ui, area, icon.id, &icon.tooltip);
            if ui.right_clicked(area) {
                clicked = Some((icon.id, Button::Right));
            }
            let image = Rect::new(area.x + (SLOT - ICON) / 2.0, (ui.height() - ICON) / 2.0, ICON, ICON);
            if !ui.image(image, &icon.image_key, || icon.image.as_deref().cloned()) {
                ui.fill(image.inset(3.0), 3.0, ui.theme.text_dim);
            }
        }
        if overflow {
            let area = slot(x, ui.height());
            x = area.x;
            if ui.hot(area, 5.0) {
                self.expanded = !self.expanded;
            }
            label::name(ui, area, if self.expanded { "Mostrar menos" } else { "Mostrar mais ícones" });
            let arrow = if self.expanded { '\u{E76C}' } else { '\u{E76B}' };
            ui.glyph(area, arrow, 10.0, ui.theme.text);
        }
        (x - GAP, clicked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        platform::shell::IconPixels,
        ui::{Input, View, snapshot},
    };
    use std::sync::Arc;

    #[test]
    fn extra_icons_are_collapsed() {
        assert_eq!(visible(0, false), (0, false));
        assert_eq!(visible(8, false), (8, false));
        assert_eq!(visible(9, false), (9, false));
        assert_eq!(visible(10, false), (8, true));
        assert_eq!(visible(10, true), (10, true));
    }

    /// Disco colorido de exemplo, com alfa pré-multiplicado.
    fn sample(index: usize) -> TrayIcon {
        const COLORS: [[u8; 3]; 6] =
            [[60, 70, 230], [80, 180, 60], [230, 140, 30], [40, 190, 240], [180, 80, 170], [150, 150, 150]];
        let color = COLORS[index % COLORS.len()];
        let data = (0..32 * 32)
            .flat_map(|i| {
                let (x, y) = ((i % 32) as f32 - 15.5, (i / 32) as f32 - 15.5);
                let cover = (15.5 - x.hypot(y)).clamp(0.0, 1.0);
                let part = |c: u8| (c as f32 * cover) as u8;
                [part(color[0]), part(color[1]), part(color[2]), (255.0 * cover) as u8]
            })
            .collect();
        TrayIcon {
            id: index as u64,
            tooltip: format!("Exemplo {index}"),
            image_key: format!("teste-bandeja:{index}"),
            image: (index != 1).then(|| Arc::new(IconPixels { width: 32, height: 32, data })),
        }
    }

    struct Strip {
        tray: Tray,
        icons: Vec<TrayIcon>,
        start: f32,
        clicked: Vec<(u64, Button)>,
    }

    impl View for Strip {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.fill(Rect::new(0.0, 0.0, ui.width(), ui.height()), 0.0, ui.theme.bar);
            let (start, clicked) = self.tray.draw(ui, ui.width() - 8.0, &self.icons);
            self.start = start;
            self.clicked.extend(clicked);
        }
    }

    /// Grava `target/snapshots/bandeja-*.png`. Nenhum clique é repassado.
    #[test]
    fn strip() {
        let folder = std::path::Path::new("target/snapshots");
        std::fs::create_dir_all(folder).unwrap();
        let click = |x: f32| Input {
            cursor: Some((x, 14.0)),
            press: Some((x, 14.0)),
            released: true,
            ..Default::default()
        };
        let right_click =
            |x: f32| Input { cursor: Some((x, 14.0)), right_released: true, ..Default::default() };
        let hover = |x: f32| Input { cursor: Some((x, 14.0)), ..Default::default() };
        let size = (400.0, 28.0);
        for dark in [true, false] {
            let theme = if dark { "dark" } else { "light" };
            let shot = |name: &str, count: usize, events: &[Input]| {
                let icons = (0..count).map(sample).collect();
                let mut view = Strip { tray: Tray::default(), icons, start: 0.0, clicked: Vec::new() };
                let path = folder.join(format!("bandeja-{name}-{theme}.png"));
                snapshot(&mut view, size, dark, events, &path);
                view
            };
            let few = shot("poucos", 3, &[hover(380.0)]);
            assert_eq!(few.start, 400.0 - 8.0 - 3.0 * SLOT - GAP);
            let many = shot("muitos", 14, &[]);
            assert_eq!(many.start, 400.0 - 8.0 - 9.0 * SLOT - GAP);
            let arrow = 400.0 - 8.0 - 8.5 * SLOT;
            let open = shot("expandido", 14, &[click(arrow), hover(arrow)]);
            assert_eq!(open.start, 400.0 - 8.0 - 15.0 * SLOT - GAP);
            assert!(open.tray.expanded && open.clicked.is_empty());

            // O ícone mais à direita é o último da lista.
            let pressed = shot("cliques", 3, &[click(380.0), right_click(356.0), hover(356.0)]);
            assert_eq!(pressed.clicked, [(2, Button::Left), (1, Button::Right)]);
        }
    }
}
