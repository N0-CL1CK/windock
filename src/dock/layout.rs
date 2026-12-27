//! Posições e ampliação dos ícones. Só matemática, em pixels.

use std::f32::consts::FRAC_PI_2;

/// Alcance da ampliação, em larguras de célula para cada lado do cursor.
const REACH: f32 = 2.8;

#[derive(Debug, Clone, Copy)]
pub struct Metrics {
    pub icon: f32,
    pub magnified: f32,
    /// Espaço entre ícones.
    pub gap: f32,
    /// Margem interna da barra.
    pub pad: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Slot {
    /// `presence` vai de 0 (ausente) a 1 e anima a entrada e a saída.
    Icon {
        presence: f32,
    },
    Separator,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cell {
    pub left: f32,
    pub width: f32,
    /// Lado do ícone desenhado no centro da célula.
    pub icon: f32,
}

impl Cell {
    pub fn center(&self) -> f32 {
        self.left + self.width / 2.0
    }
}

#[derive(Debug, Clone)]
pub struct Layout {
    pub left: f32,
    pub right: f32,
    pub cells: Vec<Cell>,
}

#[derive(Debug, Clone, Copy)]
pub struct Cursor {
    pub x: f32,
    /// 0 sem ampliação, 1 ampliação total.
    pub strength: f32,
}

impl Metrics {
    fn rest_width(&self, slot: Slot) -> f32 {
        match slot {
            Slot::Icon { presence } => (self.icon + self.gap) * presence,
            Slot::Separator => self.gap * 3.0,
        }
    }

    fn scale(&self, slot: Slot, distance: f32, strength: f32) -> f32 {
        let reach = REACH * (self.icon + self.gap);
        if slot == Slot::Separator || distance.abs() >= reach {
            return 1.0;
        }
        let peak = (self.magnified / self.icon - 1.0).max(0.0);
        1.0 + peak * strength * (distance / reach * FRAC_PI_2).cos()
    }
}

/// Distribui os itens ao redor de `center`. Com o cursor sobre a dock, os ícones
/// crescem empurrando os vizinhos, sem deslocar o ponto que está sob o cursor.
pub fn compute(slots: &[Slot], metrics: &Metrics, center: f32, cursor: Option<Cursor>) -> Layout {
    let rest: Vec<f32> = slots.iter().map(|&s| metrics.rest_width(s)).collect();
    let rest_total: f32 = rest.iter().sum();
    let rest_left = center - rest_total / 2.0;

    let mut widths = rest.clone();
    let mut left = rest_left;
    if let Some(cursor) = cursor {
        let at = cursor.x - rest_left;
        let mut start = 0.0;
        // Quanto do conteúdo ampliado fica à esquerda do cursor.
        let mut before = at.min(0.0) + (at - rest_total).max(0.0);
        for ((width, &rest), &slot) in widths.iter_mut().zip(&rest).zip(slots) {
            *width = rest * metrics.scale(slot, start + rest / 2.0 - at, cursor.strength);
            if rest > 0.0 {
                before += *width * ((at - start) / rest).clamp(0.0, 1.0);
            }
            start += rest;
        }
        left = cursor.x - before;
    }

    let mut x = left;
    let cells = widths
        .iter()
        .zip(slots)
        .map(|(&width, &slot)| {
            let icon = match slot {
                Slot::Icon { .. } => width * metrics.icon / (metrics.icon + metrics.gap),
                Slot::Separator => 0.0,
            };
            let cell = Cell { left: x, width, icon };
            x += width;
            cell
        })
        .collect();
    Layout { left: left - metrics.pad, right: x + metrics.pad, cells }
}

/// Índice da célula sob `x`.
pub fn hit(layout: &Layout, x: f32) -> Option<usize> {
    layout.cells.iter().position(|c| x >= c.left && x < c.left + c.width)
}

#[cfg(test)]
mod tests {
    use super::*;

    const METRICS: Metrics = Metrics { icon: 50.0, magnified: 100.0, gap: 10.0, pad: 8.0 };
    const ICON: Slot = Slot::Icon { presence: 1.0 };

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    fn slots() -> Vec<Slot> {
        vec![ICON, ICON, ICON, ICON, ICON, Slot::Separator, ICON]
    }

    fn at(x: f32, strength: f32) -> Layout {
        compute(&slots(), &METRICS, 500.0, Some(Cursor { x, strength }))
    }

    #[test]
    fn rest_is_centered() {
        let layout = compute(&slots(), &METRICS, 500.0, None);
        assert!(close((layout.left + layout.right) / 2.0, 500.0));
        assert!(close(layout.right - layout.left, 6.0 * 60.0 + 30.0 + 16.0));
        assert!(close(layout.cells[0].icon, 50.0));
    }

    #[test]
    fn icon_under_cursor_reaches_full_size() {
        let rest = compute(&slots(), &METRICS, 500.0, None);
        let layout = at(rest.cells[2].center(), 1.0);
        assert!(close(layout.cells[2].icon, 100.0));
        assert!(layout.cells[1].icon < 100.0 && layout.cells[1].icon > 50.0);
    }

    #[test]
    fn point_under_cursor_does_not_move() {
        let rest = compute(&slots(), &METRICS, 500.0, None);
        for step in 0..=20 {
            let x = rest.cells[0].left + step as f32 * 19.0;
            let Some(i) = hit(&rest, x) else { continue };
            let fraction = (x - rest.cells[i].left) / rest.cells[i].width;
            for strength in [0.0, 0.4, 1.0] {
                let cell = at(x, strength).cells[i];
                assert!(close(cell.left + cell.width * fraction, x), "x={x} strength={strength}");
            }
        }
    }

    #[test]
    fn edges_stay_put_when_cursor_is_on_them() {
        let rest = compute(&slots(), &METRICS, 500.0, None);
        assert!(close(at(rest.left, 1.0).left, rest.left));
        assert!(close(at(rest.right, 1.0).right, rest.right));
    }

    #[test]
    fn zero_strength_matches_rest() {
        let rest = compute(&slots(), &METRICS, 500.0, None);
        let layout = at(480.0, 0.0);
        assert!(close(layout.left, rest.left) && close(layout.right, rest.right));
    }

    #[test]
    fn absent_and_empty_items_are_safe() {
        let slots = [ICON, Slot::Icon { presence: 0.0 }, ICON];
        let layout = compute(&slots, &METRICS, 500.0, Some(Cursor { x: 500.0, strength: 1.0 }));
        assert!(layout.cells.iter().all(|c| c.left.is_finite() && c.width.is_finite()));
        assert_eq!(layout.cells[1].width, 0.0);
        assert!(compute(&[], &METRICS, 500.0, None).cells.is_empty());
    }
}
