//! Cores da interface nos temas claro e escuro.

use crate::render::color;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    /// Fundo da barra superior, sem a opacidade da configuração.
    pub bar: D2D1_COLOR_F,
    /// Fundo dos painéis.
    pub panel: D2D1_COLOR_F,
    pub border: D2D1_COLOR_F,
    /// Blocos dentro de um painel.
    pub card: D2D1_COLOR_F,
    pub text: D2D1_COLOR_F,
    pub text_dim: D2D1_COLOR_F,
    pub accent: D2D1_COLOR_F,
    pub on_accent: D2D1_COLOR_F,
    /// Realce sob o cursor.
    pub hover: D2D1_COLOR_F,
}

impl Theme {
    pub fn new(dark: bool) -> Self {
        let accent = color(0.04, 0.52, 1.0, 1.0);
        let on_accent = color(1.0, 1.0, 1.0, 1.0);
        if dark {
            Self {
                dark,
                bar: color(0.09, 0.09, 0.11, 1.0),
                // Opaco: sem desfoque, o texto de trás atrapalharia a leitura.
                panel: color(0.14, 0.14, 0.16, 1.0),
                border: color(1.0, 1.0, 1.0, 0.14),
                card: color(1.0, 1.0, 1.0, 0.08),
                text: color(1.0, 1.0, 1.0, 0.95),
                text_dim: color(1.0, 1.0, 1.0, 0.55),
                accent,
                on_accent,
                hover: color(1.0, 1.0, 1.0, 0.12),
            }
        } else {
            Self {
                dark,
                bar: color(0.96, 0.96, 0.97, 1.0),
                panel: color(0.95, 0.95, 0.96, 1.0),
                border: color(0.0, 0.0, 0.0, 0.14),
                card: color(1.0, 1.0, 1.0, 0.75),
                text: color(0.0, 0.0, 0.0, 0.88),
                text_dim: color(0.0, 0.0, 0.0, 0.5),
                accent,
                on_accent,
                hover: color(0.0, 0.0, 0.0, 0.08),
            }
        }
    }
}
