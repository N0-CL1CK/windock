//! Painel: Som.

use super::control_center::{perform, sound};
use crate::{
    platform::{audio, shell},
    ui::{Align, Rect, Style, Ui, View},
};

pub const WIDTH: f32 = 290.0;

const MARGIN: f32 = 12.0;
const LINKS: [(&str, &str); 2] =
    [("Volume de cada app", "ms-settings:apps-volume"), ("Configurações de som", "ms-settings:sound")];

pub struct Sound;

impl View for Sound {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if let Some(target) = draw(ui, audio::state().as_ref(), perform) {
            super::close();
            shell::launch(target);
        }
    }
}

/// Devolve a tela de configurações escolhida.
fn draw(
    ui: &mut Ui<'_>,
    state: Option<&audio::State>,
    act: impl FnMut(super::control_center::Action),
) -> Option<&'static str> {
    let block = Rect::new(MARGIN, MARGIN, WIDTH - 2.0 * MARGIN, 72.0);
    match state {
        Some(state) => {
            let mut actions = Vec::new();
            sound(ui, block, state, &mut actions);
            actions.into_iter().for_each(act);
        }
        None => {
            let style = Style { align: Align::Center, color: ui.theme.text_dim, ..ui.style(13.0) };
            ui.text(block, "Nenhuma saída de som", style);
        }
    }
    super::links(ui, block.bottom() + 8.0, WIDTH, &LINKS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Input, snapshot};

    struct Screen(Option<audio::State>, Option<&'static str>);

    impl View for Screen {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.1 = draw(ui, self.0.as_ref(), |_| ()).or(self.1);
        }
    }

    /// Grava `target/snapshots/som-*.png` para conferência visual.
    #[test]
    fn screens() {
        let folder = std::path::Path::new("target/snapshots");
        std::fs::create_dir_all(folder).unwrap();
        for (theme, dark) in [("dark", true), ("light", false)] {
            let state = audio::State { volume: 0.6, muted: false, device: "Alto-falantes (Realtek)".into() };
            let mut view = Screen(Some(state), None);
            let at = Some((60.0, 130.0));
            let click = Input { cursor: at, press: at, released: true, ..Default::default() };
            let path = folder.join(format!("som-{theme}.png"));
            assert_eq!(snapshot(&mut view, (WIDTH, 148.0), dark, &[click], &path), 148.0);
            assert_eq!(view.1, Some("ms-settings:sound"));
        }
    }
}
