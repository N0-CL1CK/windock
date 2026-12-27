//! Kit de interface. Cada quadro chama `View::ui`, que desenha e responde ao mouse na mesma passada.
//! Medidas em pixels a 100% de escala.

mod theme;
mod widgets;
mod window;

pub use crate::render::{Align, Style, color};
pub use theme::Theme;
pub use widgets::TITLE_BAR;
pub use window::{
    Kind, View, activate, bounds, close_to, create, frame, needs_frame, post_wake, set_bounds, show,
    shutdown, wake,
};

use crate::{platform::shell::IconPixels, render::Surface};
use std::{mem::ManuallyDrop, time::Duration};
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows_numerics::Matrix3x2;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// Diminui `by` em cada lado; negativo aumenta.
    pub fn inset(&self, by: f32) -> Self {
        Self::new(self.x + by, self.y + by, self.w - 2.0 * by, self.h - 2.0 * by)
    }

    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() }
    }
}

/// O que o mouse fez desde o último quadro.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Input {
    pub cursor: Option<(f32, f32)>,
    /// Onde o botão esquerdo foi pressionado; vale até o quadro em que ele é solto.
    pub press: Option<(f32, f32)>,
    pub released: bool,
    pub right_released: bool,
    /// Passos da roda: positivo para cima.
    pub wheel: f32,
    /// Tecla pressionada, como código virtual do Windows.
    pub key: Option<u16>,
}

impl Input {
    fn has_events(&self) -> bool {
        self.released || self.right_released || self.wheel != 0.0 || self.key.is_some()
    }

    /// Mantém só o que continua valendo no próximo quadro.
    fn settle(&mut self) {
        if self.released {
            self.press = None;
        }
        self.released = false;
        self.right_released = false;
        self.wheel = 0.0;
        self.key = None;
    }
}

/// Pedidos feitos durante o quadro.
#[derive(Default)]
struct Requests {
    animate: bool,
    height: Option<f32>,
    wake_in: Option<Duration>,
    region: Option<Rect>,
}

pub struct Ui<'a> {
    pub theme: Theme,
    surface: &'a Surface,
    width: f32,
    height: f32,
    scale: f32,
    input: Input,
    /// Área visível atual: fora dela não há cliques.
    clip: Option<Rect>,
    requests: Requests,
}

impl<'a> Ui<'a> {
    fn new(surface: &'a Surface, (width, height): (f32, f32), scale: f32, input: Input, dark: bool) -> Self {
        unsafe { surface.context.SetTransform(&Matrix3x2::scale(scale, scale)) };
        let theme = Theme::new(dark);
        Self { theme, surface, width, height, scale, input, clip: None, requests: Requests::default() }
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    /// Escala do monitor: 1 em 100%.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    // --- Pedidos ---

    /// Desenha outro quadro em seguida, para animações.
    pub fn animate(&mut self) {
        self.requests.animate = true;
    }

    /// Redesenha depois de `delay`, mesmo sem nenhum evento.
    pub fn wake_in(&mut self, delay: Duration) {
        self.requests.wake_in = Some(self.requests.wake_in.map_or(delay, |current| current.min(delay)));
    }

    /// Altura que o conteúdo ocupa. O painel se ajusta a ela.
    pub fn set_height(&mut self, height: f32) {
        self.requests.height = Some(height);
    }

    /// Parte da janela que recebe o mouse; nada aparece fora dela. Só em `Kind::Overlay`.
    pub fn set_region(&mut self, region: Rect) {
        self.requests.region = Some(region);
    }

    // --- Mouse ---

    fn reaches(&self, rect: Rect, point: Option<(f32, f32)>) -> bool {
        point.is_some_and(|p| rect.contains(p) && self.clip.is_none_or(|clip| clip.contains(p)))
    }

    /// Tecla pressionada desde o último quadro. Esc não chega aqui: fecha o painel.
    pub fn key(&self) -> Option<u16> {
        self.input.key
    }

    pub fn cursor(&self) -> Option<(f32, f32)> {
        self.input.cursor
    }

    pub fn hovered(&self, rect: Rect) -> bool {
        self.reaches(rect, self.input.cursor)
    }

    /// Botão pressionado dentro de `rect` e ainda não solto, mesmo que o cursor tenha saído.
    pub fn held(&self, rect: Rect) -> bool {
        self.reaches(rect, self.input.press) && !self.input.released
    }

    pub fn clicked(&self, rect: Rect) -> bool {
        self.input.released && self.reaches(rect, self.input.press) && self.hovered(rect)
    }

    pub fn right_clicked(&self, rect: Rect) -> bool {
        self.input.right_released && self.hovered(rect)
    }

    /// Passos da roda do mouse sobre `rect`.
    pub fn wheel(&self, rect: Rect) -> f32 {
        if self.hovered(rect) { self.input.wheel } else { 0.0 }
    }

    // --- Desenho ---

    pub fn fill(&self, rect: Rect, radius: f32, fill: D2D1_COLOR_F) {
        self.surface.fill_round(rect.d2d(), radius, fill);
    }

    pub fn stroke(&self, rect: Rect, radius: f32, width: f32, stroke: D2D1_COLOR_F) {
        self.surface.stroke_round(rect.d2d(), radius, width, stroke);
    }

    pub fn text(&self, rect: Rect, text: &str, style: Style) {
        self.surface.draw_text(text, &style, rect.x, rect.y, rect.w, rect.h);
    }

    /// Largura e altura do texto; `width` limita a linha quando o estilo quebra o texto.
    pub fn measure(&self, text: &str, style: Style, width: f32) -> (f32, f32) {
        self.surface.measure_text(text, &style, width)
    }

    /// Texto na cor padrão do tema.
    pub fn style(&self, size: f32) -> Style {
        let text = self.theme.text;
        Style { size, color: text, ..Style::default() }
    }

    /// Símbolo da fonte Segoe MDL2 Assets, que existe no Windows 10 e no 11.
    pub fn glyph(&self, rect: Rect, glyph: char, size: f32, fill: D2D1_COLOR_F) {
        let font = Some("Segoe MDL2 Assets");
        let style = Style { font, align: Align::Center, color: fill, ..self.style(size) };
        self.text(rect, glyph.encode_utf8(&mut [0; 4]), style);
    }

    /// Imagem guardada sob `key`; `load` só roda na primeira vez. Informa se havia imagem.
    pub fn image(&self, rect: Rect, key: &str, load: impl FnOnce() -> Option<IconPixels>) -> bool {
        let Some(image) = self.surface.image(key, load) else { return false };
        let mode = D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC;
        unsafe { self.surface.context.DrawBitmap(&image, Some(&rect.d2d()), 1.0, mode, None, None) };
        true
    }

    /// Limita desenho e cliques a `rect`, para listas com rolagem.
    pub fn clipped(&mut self, rect: Rect, content: impl FnOnce(&mut Self)) {
        let outer = self.clip.replace(rect);
        unsafe { self.surface.context.PushAxisAlignedClip(&rect.d2d(), D2D1_ANTIALIAS_MODE_ALIASED) };
        content(self);
        unsafe { self.surface.context.PopAxisAlignedClip() };
        self.clip = outer;
    }
}

impl Ui<'_> {
    /// Como `clipped`, com o conteúdo transparente conforme `opacity`, de 0 a 1.
    pub fn faded(&mut self, rect: Rect, opacity: f32, content: impl FnOnce(&mut Self)) {
        if opacity >= 1.0 {
            return self.clipped(rect, content);
        }
        let outer = self.clip.replace(rect);
        let layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: rect.d2d(),
            geometricMask: ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_ALIASED,
            maskTransform: Matrix3x2::identity(),
            opacity: opacity.max(0.0),
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe { self.surface.context.PushLayer(&layer, None) };
        content(self);
        unsafe { self.surface.context.PopLayer() };
        self.clip = outer;
    }
}

/// Desenha uma tela fora do monitor, aplicando os eventos na ordem, e grava um PNG.
#[cfg(test)]
pub fn snapshot(
    view: &mut dyn View,
    (width, height): (f32, f32),
    dark: bool,
    events: &[Input],
    path: &std::path::Path,
) -> f32 {
    use crate::render::snapshot::Snapshot;
    const SCALE: f32 = 2.0;
    let target = Snapshot::new((width * SCALE) as u32, (height * SCALE) as u32).expect("superfície de teste");
    let mut used = height;
    for &input in events.iter().chain([&Input::default()]) {
        target
            .surface
            .draw(|surface| {
                let mut ui = Ui::new(surface, (width, height), SCALE, input, dark);
                ui.fill(Rect::new(0.0, 0.0, width, height), 0.0, ui.theme.panel);
                view.ui(&mut ui);
                used = ui.requests.height.unwrap_or(height);
            })
            .expect("desenho de teste");
    }
    target.save(path).expect("captura de teste");
    used
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_needs_press_and_release_inside() {
        let area = Rect::new(10.0, 10.0, 20.0, 20.0);
        let target = crate::render::snapshot::Snapshot::new(4, 4).unwrap();
        let ui = |input| Ui::new(&target.surface, (100.0, 100.0), 1.0, input, true);
        let (inside, outside) = (Some((15.0, 15.0)), Some((50.0, 50.0)));
        let released = Input { cursor: inside, press: inside, released: true, ..Default::default() };
        assert!(ui(released).clicked(area));
        assert!(!ui(Input { press: outside, ..released }).clicked(area));
        assert!(!ui(Input { cursor: outside, ..released }).clicked(area));
        assert!(!ui(Input { released: false, ..released }).clicked(area));
        assert!(ui(Input { cursor: outside, released: false, ..released }).held(area));
    }

    #[test]
    fn events_last_one_frame() {
        let mut input = Input {
            cursor: Some((1.0, 1.0)),
            press: Some((1.0, 1.0)),
            released: true,
            right_released: true,
            wheel: 1.0,
            key: Some(13),
        };
        input.settle();
        assert_eq!(input, Input { cursor: Some((1.0, 1.0)), ..Default::default() });
    }
}
