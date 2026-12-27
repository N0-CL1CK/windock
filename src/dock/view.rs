//! Desenho da dock. Recebe tudo pronto e não altera estado.

use super::{
    items::{Item, Kind},
    layout::{Cell, Layout, Metrics},
};
use crate::render::{Label, Surface, color};
use windows::Win32::Graphics::Direct2D::{
    Common::{D2D_RECT_F, D2D1_COLOR_F},
    *,
};
use windows_numerics::Vector2;

/// Altura máxima do pulo, em relação ao ícone.
pub const BOUNCE: f32 = 0.5;

pub struct Scene<'a> {
    pub items: &'a [Item],
    pub layout: &'a Layout,
    pub metrics: Metrics,
    /// Escala do monitor: 1 em 100%.
    pub scale: f32,
    /// Borda inferior da barra.
    pub bottom: f32,
    pub canvas_width: f32,
    pub opacity: f32,
    /// Tema escuro.
    pub dark: bool,
    /// Item que mostra o nome e a opacidade desse nome.
    pub label: Option<(usize, f32)>,
    pub pressed: Option<usize>,
    /// Item arrastado e o centro onde ele está.
    pub dragged: Option<(usize, f32)>,
}

/// Cores que dependem do tema.
struct Palette {
    bar: D2D1_COLOR_F,
    edge: D2D1_COLOR_F,
    /// Separador e pontos dos apps abertos, sem a opacidade.
    mark: D2D1_COLOR_F,
    label: D2D1_COLOR_F,
    label_edge: D2D1_COLOR_F,
    text: D2D1_COLOR_F,
}

impl Scene<'_> {
    fn palette(&self) -> Palette {
        if self.dark {
            Palette {
                bar: color(0.12, 0.12, 0.14, self.opacity),
                edge: color(1.0, 1.0, 1.0, 0.18),
                mark: color(1.0, 1.0, 1.0, 1.0),
                label: color(0.13, 0.13, 0.15, 0.92),
                label_edge: color(1.0, 1.0, 1.0, 0.16),
                text: color(1.0, 1.0, 1.0, 1.0),
            }
        } else {
            Palette {
                bar: color(0.93, 0.93, 0.95, self.opacity),
                edge: color(1.0, 1.0, 1.0, 0.35),
                mark: color(0.0, 0.0, 0.0, 1.0),
                label: color(0.97, 0.97, 0.98, 0.95),
                label_edge: color(0.0, 0.0, 0.0, 0.14),
                text: color(0.0, 0.0, 0.0, 0.88),
            }
        }
    }
}

fn fade(color: D2D1_COLOR_F, by: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { a: color.a * by, ..color }
}

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F { left, top, right, bottom }
}

fn grow(r: D2D_RECT_F, by: f32) -> D2D_RECT_F {
    rect(r.left - by, r.top - by, r.right + by, r.bottom + by)
}

pub fn draw(surface: &Surface, scene: &Scene) {
    draw_bar(surface, scene);
    for (index, (item, cell)) in scene.items.iter().zip(&scene.layout.cells).enumerate() {
        match item.kind {
            Kind::Separator => draw_separator(surface, scene, cell),
            // Fica para o fim, por cima dos outros.
            _ if scene.dragged.is_some_and(|(dragged, _)| dragged == index) => {}
            _ => draw_item(surface, scene, item, cell, scene.pressed == Some(index)),
        }
    }
    if let Some((index, center)) = scene.dragged
        && let (Some(item), Some(cell)) = (scene.items.get(index), scene.layout.cells.get(index))
    {
        let cell = Cell { left: center - cell.width / 2.0, ..*cell };
        draw_item(surface, scene, item, &cell, false);
    }
    if let Some((index, opacity)) = scene.label
        && let (Some(item), Some(cell)) = (scene.items.get(index), scene.layout.cells.get(index))
        && let Some(label) = &item.label
    {
        draw_label(surface, scene, label, cell, opacity);
    }
}

fn bar_top(scene: &Scene) -> f32 {
    scene.bottom - scene.metrics.icon - 2.0 * scene.metrics.pad
}

fn draw_bar(surface: &Surface, scene: &Scene) {
    let bar = rect(scene.layout.left, bar_top(scene), scene.layout.right, scene.bottom);
    let radius = (bar.bottom - bar.top) * 0.28;
    let line = scene.scale.round().max(1.0);
    for step in 1..=5 {
        let by = step as f32 * line;
        surface.stroke_round(grow(bar, by), radius + by, line, color(0.0, 0.0, 0.0, 0.07 / step as f32));
    }
    let palette = scene.palette();
    surface.fill_round(bar, radius, palette.bar);
    surface.stroke_round(grow(bar, -line / 2.0), radius, line, palette.edge);
}

fn draw_separator(surface: &Surface, scene: &Scene, cell: &Cell) {
    let half = (scene.scale / 2.0).max(0.5);
    let x = cell.center().round();
    let (top, bottom) = (bar_top(scene) + scene.metrics.pad * 1.5, scene.bottom - scene.metrics.pad * 1.5);
    surface.fill_round(rect(x - half, top, x + half, bottom), 0.0, fade(scene.palette().mark, 0.25));
}

fn draw_item(surface: &Surface, scene: &Scene, item: &Item, cell: &Cell, pressed: bool) {
    let base = scene.bottom - scene.metrics.pad - item.bounce_height() * scene.metrics.icon * BOUNCE;
    let center = cell.center() + item.shift;
    let left = center - cell.icon / 2.0;
    let area = rect(left, base - cell.icon, left + cell.icon, base);
    let opacity = item.presence * if pressed { 0.65 } else { 1.0 };
    match &item.icon {
        Some(icon) => unsafe {
            let mode = D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC;
            surface.context.DrawBitmap(icon, Some(&area), opacity, mode, None, None);
        },
        None => surface.fill_round(
            grow(area, -cell.icon * 0.08),
            cell.icon * 0.2,
            color(0.45, 0.47, 0.52, opacity),
        ),
    }
    if !item.windows.is_empty() {
        let radius = 2.0 * scene.scale;
        let point = Vector2 { x: center, y: scene.bottom - scene.metrics.pad / 2.0 };
        unsafe {
            surface.brush.SetColor(&fade(scene.palette().mark, 0.75 * item.presence));
            let dot = D2D1_ELLIPSE { point, radiusX: radius, radiusY: radius };
            surface.context.FillEllipse(&dot, &surface.brush);
        }
    }
}

fn draw_label(surface: &Surface, scene: &Scene, label: &Label, cell: &Cell, opacity: f32) {
    let s = scene.scale;
    let (width, height) = (label.width + 22.0 * s, label.height + 10.0 * s);
    let edge = 4.0 * s;
    let left = (cell.center() - width / 2.0).min(scene.canvas_width - width - edge).max(edge).round();
    let bottom = (scene.bottom - scene.metrics.pad - cell.icon - 10.0 * s).round();
    let pill = rect(left, bottom - height, left + width, bottom);
    let radius = 7.0 * s;
    let palette = scene.palette();
    surface.fill_round(pill, radius, fade(palette.label, opacity));
    surface.stroke_round(pill, radius, s.round().max(1.0), fade(palette.label_edge, opacity));
    unsafe {
        surface.brush.SetColor(&fade(palette.text, opacity));
        let origin = Vector2 { x: left + 11.0 * s, y: bottom - height + 5.0 * s };
        surface.context.DrawTextLayout(origin, &label.layout, &surface.brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{dock::layout, render::snapshot::Snapshot};

    /// Grava `target/snapshots/dock-*.png` para conferência visual.
    #[test]
    fn themes() {
        let folder = std::path::Path::new("target/snapshots");
        std::fs::create_dir_all(folder).unwrap();
        for (theme, dark) in [("dark", true), ("light", false)] {
            let target = Snapshot::new(420, 140).unwrap();
            let item = |kind, name: &str| Item::new(kind, name.into(), name.into(), name.into());
            let mut items =
                [item(Kind::Pinned, "Aplicativo"), item(Kind::Separator, ""), item(Kind::Trash, "Lixeira")];
            items[0].windows.push(Default::default());
            items[0].label = target.surface.label("Aplicativo", 13.0).ok();
            let slots: Vec<_> = items.iter().map(Item::slot).collect();
            let metrics = Metrics { icon: 56.0, magnified: 56.0, gap: 5.6, pad: 9.0 };
            let layout = layout::compute(&slots, &metrics, 210.0, None);
            let scene = Scene {
                items: &items,
                layout: &layout,
                metrics,
                scale: 1.0,
                bottom: 130.0,
                canvas_width: 420.0,
                opacity: 0.5,
                dark,
                label: Some((0, 1.0)),
                pressed: None,
                dragged: None,
            };
            target.surface.draw(|surface| draw(surface, &scene)).unwrap();
            target.save(&folder.join(format!("dock-{theme}.png"))).unwrap();
        }
    }
}
