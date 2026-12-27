//! Painel: Central de Controle. Cada bloco só aparece se o computador tiver o recurso.

use crate::platform::{appearance, audio, bluetooth, brightness, media, network};
use crate::ui::{Align, Rect, Style, Ui, View};

pub const WIDTH: f32 = 320.0;

/// Margem do painel e espaço entre os blocos.
const MARGIN: f32 = 12.0;
const GAP: f32 = 10.0;
/// Recuo dentro de um bloco.
const PAD: f32 = 12.0;
const TOGGLE_ROW: f32 = 44.0;
/// Largura do bloco do modo escuro quando divide a linha com Wi-Fi e Bluetooth.
const DARK_WIDTH: f32 = 110.0;
const SLIDER: f32 = 26.0;

pub struct ControlCenter;

impl View for ControlCenter {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        draw(ui, &Data::read()).into_iter().for_each(perform);
    }
}

/// O que o painel mostra. Separado dos serviços para as capturas usarem dados fixos.
struct Data {
    network: network::State,
    bluetooth: Option<bool>,
    dark: bool,
    sound: Option<audio::State>,
    monitors: Vec<brightness::Monitor>,
    track: Option<media::Track>,
}

impl Data {
    fn read() -> Self {
        Self {
            network: network::state(),
            bluetooth: bluetooth::state(),
            dark: appearance::state().dark,
            sound: audio::state(),
            monitors: brightness::state(),
            track: media::state(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Wifi(bool),
    Bluetooth(bool),
    Dark(bool),
    Volume(f32),
    Muted(bool),
    Brightness(usize, f32),
    TogglePlay,
    Next,
    Previous,
}

pub fn perform(action: Action) {
    match action {
        Action::Wifi(on) => network::set_wifi(on),
        Action::Bluetooth(on) => bluetooth::set_on(on),
        Action::Dark(dark) => appearance::set_dark(dark),
        Action::Volume(volume) => audio::set_volume(volume),
        Action::Muted(muted) => audio::set_muted(muted),
        Action::Brightness(index, level) => brightness::set(index, level),
        Action::TogglePlay => media::toggle_play(),
        Action::Next => media::next(),
        Action::Previous => media::previous(),
    }
}

/// Onde fica cada bloco.
struct Layout {
    /// Wi-Fi e Bluetooth.
    radios: Option<Rect>,
    dark: Rect,
    sound: Option<Rect>,
    brightness: Option<Rect>,
    media: Option<Rect>,
    height: f32,
}

fn layout(data: &Data) -> Layout {
    let width = WIDTH - 2.0 * MARGIN;
    let mut y = MARGIN;
    let mut block = |height: f32| {
        let rect = Rect::new(MARGIN, y, width, height);
        y += height + GAP;
        rect
    };
    let rows = data.network.wifi.is_some() as u8 + data.bluetooth.is_some() as u8;
    let (radios, dark) = if rows == 0 {
        (None, block(56.0))
    } else {
        let top = block((rows as f32 * TOGGLE_ROW + PAD).max(96.0));
        let radios = Rect { w: width - DARK_WIDTH - GAP, ..top };
        (Some(radios), Rect { x: top.right() - DARK_WIDTH, w: DARK_WIDTH, ..top })
    };
    let sound = data.sound.is_some().then(|| block(72.0));
    let count = data.monitors.len() as f32;
    let brightness = (count > 0.0).then(|| {
        let row = SLIDER + if count > 1.0 { 18.0 } else { 0.0 };
        block(32.0 + count * row + (count - 1.0) * 8.0 + PAD)
    });
    let media = data.track.is_some().then(|| block(104.0));
    Layout { radios, dark, sound, brightness, media, height: y - GAP + MARGIN }
}

fn draw(ui: &mut Ui<'_>, data: &Data) -> Vec<Action> {
    let layout = layout(data);
    let mut actions = Vec::new();
    if let Some(rect) = layout.radios {
        radios(ui, rect, data, &mut actions);
    }
    dark_mode(ui, layout.dark, data.dark, &mut actions);
    if let (Some(rect), Some(state)) = (layout.sound, &data.sound) {
        sound(ui, rect, state, &mut actions);
    }
    if let Some(rect) = layout.brightness {
        screens(ui, rect, &data.monitors, &mut actions);
    }
    if let (Some(rect), Some(track)) = (layout.media, &data.track) {
        card(ui, rect);
        now_playing(ui, rect, track, &mut actions);
    }
    ui.set_height(layout.height);
    actions
}

fn card(ui: &Ui<'_>, rect: Rect) {
    ui.fill(rect, 12.0, ui.theme.card);
    ui.stroke(rect.inset(0.5), 11.5, 1.0, ui.theme.border);
}

fn bold(ui: &Ui<'_>, size: f32) -> Style {
    Style { weight: 600, ..ui.style(size) }
}

fn dim(ui: &Ui<'_>, size: f32) -> Style {
    Style { color: ui.theme.text_dim, ..ui.style(size) }
}

/// Botão redondo com contorno, para não sumir sobre o bloco no tema claro.
fn toggle(ui: &Ui<'_>, rect: Rect, glyph: char, on: bool) -> bool {
    let clicked = ui.round_toggle(rect, glyph, on);
    if !on {
        ui.stroke(rect.inset(0.5), rect.h / 2.0, 1.0, ui.theme.border);
    }
    clicked
}

fn radios(ui: &Ui<'_>, rect: Rect, data: &Data, actions: &mut Vec<Action>) {
    card(ui, rect);
    let wifi = data.network.wifi.map(|on| {
        let status = match &data.network.connection {
            _ if !on => "Desligado",
            network::Connection::Wifi { name, .. } => name,
            _ => "Ligado",
        };
        ('\u{E701}', "Wi-Fi", status, on, Action::Wifi(!on))
    });
    let bluetooth = data.bluetooth.map(|on| {
        let status = if on { "Ligado" } else { "Desligado" };
        ('\u{E702}', "Bluetooth", status, on, Action::Bluetooth(!on))
    });
    let rows: Vec<_> = wifi.into_iter().chain(bluetooth).collect();
    let mut y = rect.y + (rect.h - rows.len() as f32 * TOGGLE_ROW) / 2.0;
    for (glyph, name, status, on, action) in rows {
        if toggle(ui, Rect::new(rect.x + 10.0, y + 6.0, 32.0, 32.0), glyph, on) {
            actions.push(action);
        }
        let text = Rect::new(rect.x + 50.0, y + 5.0, rect.w - 58.0, 18.0);
        ui.text(text, name, bold(ui, 13.0));
        ui.text(Rect { y: y + 22.0, h: 16.0, ..text }, status, dim(ui, 11.0));
        y += TOGGLE_ROW;
    }
}

/// Em pé quando divide a linha; deitado quando ocupa a largura toda.
fn dark_mode(ui: &Ui<'_>, rect: Rect, on: bool, actions: &mut Vec<Action>) {
    card(ui, rect);
    let status = if on { "Ativado" } else { "Desativado" };
    let (button, name, state, align) = if rect.w > DARK_WIDTH {
        let button = Rect::new(rect.x + 10.0, rect.y + (rect.h - 32.0) / 2.0, 32.0, 32.0);
        let name = Rect::new(rect.x + 50.0, button.y - 1.0, rect.w - 58.0, 18.0);
        (button, name, Rect { y: name.y + 18.0, h: 16.0, ..name }, Align::Left)
    } else {
        let top = rect.y + (rect.h - 76.0) / 2.0;
        let button = Rect::new(rect.x + (rect.w - 36.0) / 2.0, top, 36.0, 36.0);
        let name = Rect::new(rect.x + 4.0, top + 43.0, rect.w - 8.0, 18.0);
        (button, name, Rect { y: name.y + 18.0, h: 15.0, ..name }, Align::Center)
    };
    if toggle(ui, button, '\u{E708}', on) {
        actions.push(Action::Dark(!on));
    }
    ui.text(name, "Modo escuro", Style { align, ..bold(ui, 12.5) });
    ui.text(state, status, Style { align, ..dim(ui, 11.0) });
}

/// Controle deslizante que só devolve valor diferente do atual.
fn level(ui: &Ui<'_>, rect: Rect, glyph: char, value: f32) -> Option<f32> {
    let new = ui.slider(rect, glyph, value);
    new.filter(|new| (new - value).abs() > 0.001)
}

pub(super) fn sound(ui: &Ui<'_>, rect: Rect, state: &audio::State, actions: &mut Vec<Action>) {
    card(ui, rect);
    let inner = rect.inset(PAD);
    ui.text(Rect::new(inner.x, rect.y + 8.0, 40.0, 18.0), "Som", bold(ui, 13.0));
    let device = Rect::new(inner.x + 44.0, rect.y + 8.0, inner.w - 44.0, 18.0);
    ui.text(device, &state.device, Style { align: Align::Right, ..dim(ui, 11.0) });
    let slider = Rect::new(inner.x, rect.y + 34.0, inner.w - 36.0, SLIDER);
    let glyph = if state.muted { '\u{E74F}' } else { '\u{E767}' };
    if let Some(volume) = level(ui, slider, glyph, state.volume) {
        // Arrastar o volume tira o mudo, como no macOS.
        if state.muted && volume > 0.0 {
            actions.push(Action::Muted(false));
        }
        actions.push(Action::Volume(volume));
    }
    let mute = Rect::new(inner.right() - 28.0, slider.y - 1.0, 28.0, 28.0);
    if toggle(ui, mute, '\u{E74F}', state.muted) {
        actions.push(Action::Muted(!state.muted));
    }
}

fn screens(ui: &Ui<'_>, rect: Rect, monitors: &[brightness::Monitor], actions: &mut Vec<Action>) {
    card(ui, rect);
    let inner = rect.inset(PAD);
    ui.text(Rect::new(inner.x, rect.y + 8.0, inner.w, 18.0), "Brilho", bold(ui, 13.0));
    let mut y = rect.y + 32.0;
    for (index, monitor) in monitors.iter().enumerate() {
        if monitors.len() > 1 {
            ui.text(Rect::new(inner.x, y, inner.w, 16.0), &monitor.name, dim(ui, 11.0));
            y += 18.0;
        }
        let slider = Rect::new(inner.x, y, inner.w, SLIDER);
        if let Some(new) = level(ui, slider, '\u{E706}', monitor.level) {
            actions.push(Action::Brightness(index, new));
        }
        y += SLIDER + 8.0;
    }
}

/// Capa, nome e botões da música, sem o fundo.
pub fn now_playing(ui: &Ui<'_>, rect: Rect, track: &media::Track, actions: &mut Vec<Action>) {
    let art = Rect::new(rect.x + PAD, rect.y + 10.0, 48.0, 48.0);
    cover(ui, art, track);
    let title = Rect::new(art.right() + 10.0, art.y + 5.0, rect.right() - art.right() - 10.0 - PAD, 20.0);
    let name = if track.title.is_empty() { "Sem título" } else { &track.title };
    if track.artist.is_empty() {
        // Sozinho, o título fica no meio da capa.
        ui.text(Rect { y: art.y, h: art.h, ..title }, name, bold(ui, 13.0));
    } else {
        ui.text(title, name, bold(ui, 13.0));
        ui.text(Rect { y: title.y + 20.0, h: 18.0, ..title }, &track.artist, dim(ui, 12.0));
    }
    let play = if track.playing { '\u{E769}' } else { '\u{E768}' };
    let buttons = [('\u{E892}', Action::Previous), (play, Action::TogglePlay), ('\u{E893}', Action::Next)];
    let mut x = rect.x + rect.w / 2.0 - 76.0;
    for (glyph, action) in buttons {
        let button = Rect::new(x, rect.y + 66.0, 40.0, 30.0);
        if ui.hot(button, 8.0) {
            actions.push(action);
        }
        let size = if action == Action::TogglePlay { 18.0 } else { 15.0 };
        ui.glyph(button, glyph, size, ui.theme.text);
        x += 56.0;
    }
}

/// A capa sem distorção, centrada no quadrado; sem capa, um símbolo de música.
pub fn cover(ui: &Ui<'_>, area: Rect, track: &media::Track) {
    if let Some(art) = &track.art {
        let scale = area.w / art.width.max(art.height).max(1) as f32;
        let (w, h) = (art.width as f32 * scale, art.height as f32 * scale);
        let fitted = Rect::new(area.x + (area.w - w) / 2.0, area.y + (area.h - h) / 2.0, w, h);
        if ui.image(fitted, &track.art_key, || Some((**art).clone())) {
            return;
        }
    }
    ui.fill(area, area.w / 6.0, ui.theme.hover);
    ui.glyph(area, '\u{E8D6}', area.w * 0.46, ui.theme.text_dim);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::shell::IconPixels;
    use crate::ui::{Input, snapshot};
    use std::{path::PathBuf, sync::Arc};

    /// O painel com dados fixos, que mudam como os serviços mudariam.
    struct Sample {
        data: Data,
        actions: Vec<Action>,
    }

    impl View for Sample {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            for action in draw(ui, &self.data) {
                match action {
                    Action::Volume(volume) => {
                        self.data.sound.as_mut().unwrap().volume = volume;
                    }
                    Action::Muted(muted) => self.data.sound.as_mut().unwrap().muted = muted,
                    Action::Brightness(index, level) => self.data.monitors[index].level = level,
                    Action::Wifi(on) => self.data.network.wifi = Some(on),
                    Action::Bluetooth(on) => self.data.bluetooth = Some(on),
                    Action::Dark(dark) => self.data.dark = dark,
                    Action::TogglePlay | Action::Next | Action::Previous => {}
                }
                self.actions.push(action);
            }
        }
    }

    /// Uma capa 16:9 em degradê.
    fn art() -> Arc<IconPixels> {
        let (width, height) = (160u32, 90u32);
        let data = (0..height)
            .flat_map(|y| (0..width).flat_map(move |x| [200 - y as u8, 60 + y as u8, 80 + x as u8, 255]))
            .collect();
        Arc::new(IconPixels { width, height, data })
    }

    fn full() -> Data {
        Data {
            network: network::State {
                connection: network::Connection::Wifi { name: "Casa da Praia 5G".into(), bars: 3 },
                wifi: Some(true),
            },
            bluetooth: Some(false),
            dark: true,
            sound: Some(audio::State {
                volume: 0.6,
                muted: false,
                device: "Alto-falantes (Realtek High Definition Audio)".into(),
            }),
            monitors: vec![
                brightness::Monitor { name: "Tela do notebook".into(), level: 0.8 },
                brightness::Monitor { name: "DELL U2720Q".into(), level: 0.35 },
            ],
            track: Some(media::Track {
                title: "Uma música com um título bem comprido para cortar".into(),
                artist: "Artista de Exemplo".into(),
                playing: true,
                art_key: "teste-capa".into(),
                art: Some(art()),
            }),
        }
    }

    fn bare() -> Data {
        Data {
            network: network::State { connection: network::Connection::Ethernet, wifi: None },
            bluetooth: None,
            dark: false,
            sound: None,
            monitors: Vec::new(),
            track: None,
        }
    }

    /// Só som mudo, um monitor, Wi-Fi desligado e uma faixa sem capa.
    fn partial() -> Data {
        let mut data = full();
        data.network = network::State { connection: network::Connection::Offline, wifi: Some(false) };
        data.bluetooth = None;
        data.sound.as_mut().unwrap().muted = true;
        data.monitors.truncate(1);
        data.monitors[0].level = 0.0;
        data.track = Some(media::Track {
            title: String::new(),
            artist: String::new(),
            playing: false,
            art_key: String::new(),
            art: None,
        });
        data
    }

    fn render(sample: &mut Sample, dark: bool, events: &[Input], name: &str) -> f32 {
        let folder = PathBuf::from("target/snapshots");
        std::fs::create_dir_all(&folder).unwrap();
        let height = layout(&sample.data).height;
        let path = folder.join(format!("central-{name}-{}.png", if dark { "dark" } else { "light" }));
        snapshot(sample, (WIDTH, height), dark, events, &path)
    }

    /// Grava `target/snapshots/central-*.png` para conferência visual.
    #[test]
    fn snapshots() {
        for dark in [true, false] {
            for (name, data) in [("full", full()), ("bare", bare()), ("partial", partial())] {
                let expected = layout(&data).height;
                let mut sample = Sample { data, actions: Vec::new() };
                sample.data.dark = dark;
                assert_eq!(render(&mut sample, dark, &[], name), expected);
                assert!(sample.actions.is_empty());
            }
        }
    }

    #[test]
    fn absent_features_take_no_space() {
        let empty = layout(&bare());
        assert!(empty.radios.is_none() && empty.sound.is_none());
        assert!(empty.brightness.is_none() && empty.media.is_none());
        assert_eq!(empty.dark, Rect::new(12.0, 12.0, 296.0, 56.0));
        assert_eq!(empty.height, 80.0);

        let all = layout(&full());
        let radios = all.radios.unwrap();
        assert_eq!(radios.right() + GAP, all.dark.x);
        assert_eq!(all.dark.right(), WIDTH - MARGIN);
        let blocks = [radios, all.sound.unwrap(), all.brightness.unwrap(), all.media.unwrap()];
        assert!(blocks.windows(2).all(|pair| pair[0].bottom() + GAP == pair[1].y));
        assert_eq!(all.height, blocks[3].bottom() + MARGIN);

        let mut one = full();
        one.monitors.truncate(1);
        // Cada monitor a mais ganha o controle, o nome e o espaço entre eles; o primeiro, só o nome.
        assert_eq!(all.brightness.unwrap().h - layout(&one).brightness.unwrap().h, 70.0);
    }

    fn drag(from: (f32, f32), to: (f32, f32)) -> Input {
        Input { cursor: Some(to), press: Some(from), ..Default::default() }
    }

    fn click(at: (f32, f32)) -> Input {
        Input { released: true, ..drag(at, at) }
    }

    #[test]
    fn drag_shows_and_sends_the_new_level() {
        let data = full();
        let sound = layout(&data).sound.unwrap();
        let start = (sound.x + 100.0, sound.y + 47.0);
        let mut sample = Sample { data, actions: Vec::new() };
        // Para fora do controle: o arraste continua valendo.
        render(&mut sample, true, &[drag(start, (500.0, 0.0))], "drag");
        assert_eq!(sample.actions, [Action::Volume(1.0)]);
    }

    #[test]
    fn mute_button_and_volume_drag() {
        let data = partial();
        let sound = layout(&data).sound.unwrap();
        let mute = (sound.right() - PAD - 14.0, sound.y + 47.0);
        let mut sample = Sample { data, actions: Vec::new() };
        render(&mut sample, true, &[click(mute)], "mute");
        assert_eq!(sample.actions, [Action::Muted(false)]);

        sample.data.sound.as_mut().unwrap().muted = true;
        sample.actions.clear();
        render(&mut sample, false, &[drag((sound.x + 100.0, mute.1), (sound.x + 140.0, mute.1))], "mute");
        assert!(matches!(sample.actions[..], [Action::Muted(false), Action::Volume(_)]));
    }

    #[test]
    fn buttons_ask_for_the_opposite_state() {
        let data = full();
        let places = layout(&data);
        let radios = places.radios.unwrap();
        let media = places.media.unwrap();
        let top = radios.y + (radios.h - 2.0 * TOGGLE_ROW) / 2.0;
        let events = [
            click((radios.x + 26.0, top + 22.0)),
            click((radios.x + 26.0, top + TOGGLE_ROW + 22.0)),
            click((places.dark.x + places.dark.w / 2.0, places.dark.y + 30.0)),
            click((media.x + media.w / 2.0, media.y + 81.0)),
            click((media.x + media.w / 2.0 + 56.0, media.y + 81.0)),
        ];
        let mut sample = Sample { data, actions: Vec::new() };
        render(&mut sample, true, &events, "clicks");
        let expected = [
            Action::Wifi(false),
            Action::Bluetooth(true),
            Action::Dark(false),
            Action::TogglePlay,
            Action::Next,
        ];
        assert_eq!(sample.actions, expected);
    }
}
