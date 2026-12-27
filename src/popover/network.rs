//! Painel: Rede.

use crate::{
    platform::{
        network::{self, Connection, State},
        shell,
    },
    ui::{Rect, Style, Ui, View},
};

pub const WIDTH: f32 = 270.0;

const MARGIN: f32 = 12.0;
const ROW: f32 = 52.0;
const LINKS: [(&str, &str); 2] =
    [("Configurações de rede", "ms-settings:network"), ("Redes Wi-Fi", "ms-settings:network-wifi")];

pub struct Network;

impl View for Network {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let (wifi, target) = draw(ui, &network::state());
        if let Some(on) = wifi {
            network::set_wifi(on);
        }
        if let Some(target) = target {
            super::close();
            shell::launch(target);
        }
    }
}

/// Símbolo, nome e situação da conexão.
fn describe(connection: &Connection) -> (char, &str, &'static str) {
    match connection {
        Connection::Ethernet => ('\u{E839}', "Rede com fio", "Conectada à internet"),
        Connection::Wifi { name, bars } => {
            let signal = match bars {
                0 | 1 => "Sinal fraco",
                2 => "Sinal médio",
                _ => "Sinal forte",
            };
            ('\u{E701}', name, signal)
        }
        Connection::Offline => ('\u{EB55}', "Sem conexão", "Nenhuma rede com internet"),
    }
}

/// Devolve o pedido de ligar ou desligar o Wi-Fi e a tela de configurações escolhida.
fn draw(ui: &mut Ui<'_>, state: &State) -> (Option<bool>, Option<&'static str>) {
    let mut y = MARGIN;
    let (glyph, name, detail) = describe(&state.connection);
    let online = state.connection != Connection::Offline;
    row(ui, y, glyph, name, detail, online, false);
    y += ROW + 8.0;
    let mut wifi = None;
    if let Some(on) = state.wifi {
        if row(ui, y, '\u{E701}', "Wi-Fi", if on { "Ligado" } else { "Desligado" }, on, true) {
            wifi = Some(!on);
        }
        y += ROW + 8.0;
    }
    let links = if state.wifi.is_some() { &LINKS[..] } else { &LINKS[..1] };
    (wifi, super::links(ui, y, WIDTH, links))
}

/// Informa se o botão foi clicado; sem `button`, o símbolo só informa.
fn row(ui: &Ui<'_>, y: f32, glyph: char, name: &str, detail: &str, on: bool, button: bool) -> bool {
    let area = Rect::new(MARGIN, y, WIDTH - 2.0 * MARGIN, ROW);
    ui.fill(area, 12.0, ui.theme.card);
    ui.stroke(area.inset(0.5), 11.5, 1.0, ui.theme.border);
    let icon = Rect::new(area.x + 10.0, y + 10.0, 32.0, 32.0);
    let clicked = if button {
        ui.round_toggle(icon, glyph, on)
    } else {
        ui.glyph(icon, glyph, 20.0, if on { ui.theme.text } else { ui.theme.text_dim });
        false
    };
    let text = Rect::new(area.x + 52.0, y + 8.0, area.w - 62.0, 18.0);
    ui.text(text, name, Style { weight: 600, ..ui.style(13.0) });
    let dim = Style { color: ui.theme.text_dim, ..ui.style(11.0) };
    ui.text(Rect { y: y + 26.0, h: 16.0, ..text }, detail, dim);
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Input, snapshot};

    struct Screen(State, Vec<bool>);

    impl View for Screen {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.1.extend(draw(ui, &self.0).0);
        }
    }

    /// Grava `target/snapshots/rede-*.png` para conferência visual.
    #[test]
    fn screens() {
        let folder = std::path::Path::new("target/snapshots");
        std::fs::create_dir_all(folder).unwrap();
        let wifi = Connection::Wifi { name: "Casa da Praia 5G".into(), bars: 3 };
        let variants = [
            ("cabo", State { connection: Connection::Ethernet, wifi: None }, 104.0, 0),
            ("wifi", State { connection: wifi, wifi: Some(true) }, 188.0, 1),
        ];
        let at = Some((38.0, 98.0));
        let click = Input { cursor: at, press: at, released: true, ..Default::default() };
        for (name, state, height, clicks) in variants {
            for (theme, dark) in [("dark", true), ("light", false)] {
                let mut view = Screen(state.clone(), Vec::new());
                let path = folder.join(format!("rede-{name}-{theme}.png"));
                assert_eq!(snapshot(&mut view, (WIDTH, height), dark, &[click], &path), height);
                assert_eq!(view.1, vec![false; clicks]);
            }
        }
    }
}
