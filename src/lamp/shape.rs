//! Forma da janela enquanto é puxada para a dock. Só matemática.

use std::ops::Range;

/// Parte do tempo em que as laterais se curvam até o destino.
const BEND: f32 = 0.45;
/// Quando o conteúdo começa a descer.
const SLIDE: f32 = 0.2;

pub struct Shape {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    /// Ponto onde a janela desaparece.
    pub target_x: f32,
    pub target_y: f32,
    pub target_width: f32,
}

/// Uma linha da tela: onde começa e termina, e qual parte da imagem mostra (0 no topo, 1 no fim).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub y: f32,
    pub left: f32,
    pub right: f32,
    pub source: Range<f32>,
}

fn lerp(from: f32, to: f32, by: f32) -> f32 {
    from + (to - from) * by
}

fn smooth(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    value * value * (3.0 - 2.0 * value)
}

impl Shape {
    /// Linhas de 1 pixel, de cima para baixo. `progress`: 0 é a janela no lugar, 1 é nada.
    pub fn rows(&self, progress: f32) -> impl Iterator<Item = Row> {
        let bend = smooth(progress / BEND);
        let slide = ((progress - SLIDE) / (1.0 - SLIDE)).clamp(0.0, 1.0).powi(2);
        let distance = self.target_y - self.top;
        let top = self.top + slide * distance;
        let height = lerp(self.bottom - self.top, distance, bend).max(1.0);
        // O que passa do destino já entrou na dock. Só depois de curvada, para uma janela que vai
        // além dele não ser cortada de repente.
        let end = (top + height).min(lerp(self.bottom.max(self.target_y), self.target_y, bend));
        // Em pixels inteiros: uma linha entre dois pixels sairia meio transparente.
        let first = top.floor();
        let count = (end - first).ceil().max(0.0) as usize;
        let half = self.target_width / 2.0;
        let (target_left, target_right) = (self.target_x - half, self.target_x + half);
        let (left, right, start) = (self.left, self.right, self.top);
        (0..count).map(move |index| {
            let y = first + index as f32;
            let pull = bend * smooth((y - start) / distance);
            let offset = ((y - top) / height).max(0.0);
            Row {
                y,
                left: lerp(left, target_left, pull),
                right: lerp(right, target_right, pull),
                source: offset..(offset + 1.0 / height).min(1.0),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(bottom: f32) -> Shape {
        let (target_x, target_y, target_width) = (900.0, 700.0, 40.0);
        Shape { left: 100.0, top: 50.0, right: 700.0, bottom, target_x, target_y, target_width }
    }

    #[test]
    fn starts_as_the_window_and_ends_empty() {
        for bottom in [450.0, 760.0] {
            let rows: Vec<Row> = shape(bottom).rows(0.0).collect();
            assert_eq!(rows.len(), (bottom - 50.0) as usize);
            assert!(rows.iter().all(|row| (row.left, row.right) == (100.0, 700.0)));
            assert!((rows.last().unwrap().source.end - 1.0).abs() < 1e-4);
            assert_eq!(shape(bottom).rows(1.0).count(), 0);
        }
    }

    #[test]
    fn narrows_towards_the_target() {
        for step in 1..20 {
            let progress = step as f32 / 20.0;
            let rows: Vec<Row> = shape(450.0).rows(progress).collect();
            for pair in rows.windows(2) {
                assert!(pair[1].right - pair[1].left <= pair[0].right - pair[0].left + 0.01);
                assert!(pair[1].source.start >= pair[0].source.start);
            }
            assert!(rows.iter().all(|row| row.y.fract() == 0.0));
            assert!(rows.iter().all(|row| row.y < 700.0 && row.right - row.left >= 39.9));
        }
        let bent: Vec<Row> = shape(450.0).rows(0.5).collect();
        let tip = bent.last().unwrap();
        assert!((tip.left - 880.0).abs() < 1.0 && (tip.right - 920.0).abs() < 1.0);
    }
}
