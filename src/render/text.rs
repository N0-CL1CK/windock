//! Texto em uma linha ou em bloco, com reticências quando não cabe.

use super::Surface;
use windows::Win32::Graphics::{
    Direct2D::{Common::D2D1_COLOR_F, *},
    DirectWrite::*,
};
use windows::core::{HSTRING, Result, w};
use windows_numerics::Vector2;

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

impl Default for Style {
    fn default() -> Self {
        let color = super::color(0.0, 0.0, 0.0, 1.0);
        Self { size: 13.0, weight: 400, align: Align::Left, color, wrap: false, font: None }
    }
}

#[derive(Clone, Copy)]
pub struct Style {
    pub size: f32,
    /// 400 normal, 600 seminegrito, 700 negrito.
    pub weight: i32,
    pub align: Align,
    pub color: D2D1_COLOR_F,
    /// Quebra em várias linhas a partir do topo; senão, uma linha centrada na vertical.
    pub wrap: bool,
    /// `None` para a fonte da interface.
    pub font: Option<&'static str>,
}

impl Surface {
    fn layout(&self, text: &str, style: &Style, width: f32, height: f32) -> Result<IDWriteTextLayout> {
        let write = &self.gpu.write;
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let fonts = self.gpu.fonts.borrow();
            let named = style.font.map(HSTRING::from);
            let (family, collection) = match &named {
                Some(name) => (name, None),
                None => fonts.family(style.size),
            };
            let format = write.CreateTextFormat(
                family,
                collection,
                DWRITE_FONT_WEIGHT(style.weight),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                style.size,
                w!("pt-BR"),
            )?;
            format.SetTextAlignment(match style.align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            if !style.wrap {
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            }
            let trimming =
                DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
            let sign = write.CreateEllipsisTrimmingSign(&format)?;
            format.SetTrimming(&trimming, &sign)?;
            write.CreateTextLayout(&text, &format, width.max(0.0), height.max(0.0))
        }
    }

    pub fn draw_text(&self, text: &str, style: &Style, x: f32, y: f32, width: f32, height: f32) {
        let Ok(layout) = self.layout(text, style, width, height) else { return };
        unsafe {
            self.brush.SetColor(&style.color);
            let origin = Vector2 { x, y };
            let options = D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT;
            self.context.DrawTextLayout(origin, &layout, &self.brush, options);
        }
    }

    /// Largura e altura do texto. `width` limita a linha quando o estilo quebra o texto.
    pub fn measure_text(&self, text: &str, style: &Style, width: f32) -> (f32, f32) {
        let left = Style { align: Align::Left, ..*style };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        let measured = self
            .layout(text, &left, width, 10_000.0)
            .and_then(|layout| unsafe { layout.GetMetrics(&mut metrics) });
        match measured {
            Ok(()) => (metrics.widthIncludingTrailingWhitespace, metrics.height),
            Err(_) => (0.0, 0.0),
        }
    }
}
