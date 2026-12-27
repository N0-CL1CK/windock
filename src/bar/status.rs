//! Lado direito da barra: rede, som, bateria, Central de Controle, notificações e relógio.

use super::label;
use crate::{
    config::BarConfig,
    platform::{
        audio,
        network::{self, Connection},
        notifications,
        power::{self, Battery},
    },
    popover::{self, Panel},
    ui::{Align, Rect, Style, Ui},
};
use std::time::Duration;
use windows::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};

/// Quanto o volume muda a cada passo da roda do mouse.
const VOLUME_STEP: f32 = 0.05;

/// O que os serviços informam, separado do desenho para as capturas usarem dados fixos.
struct Readings {
    clock: String,
    notifications: usize,
    battery: Option<Battery>,
    sound: Option<audio::State>,
    network: network::State,
    /// Painel aberto por esta barra.
    open: Option<Panel>,
}

#[derive(Debug, PartialEq)]
enum Event {
    /// Abre o painel centrado nesta posição da barra.
    Open(Panel, f32),
    /// Passos da roda sobre o som.
    Volume(f32),
}

#[derive(Default)]
pub struct Status;

impl Status {
    /// Desenha da direita para a esquerda a partir de `right` e devolve onde começou.
    pub fn ui(&mut self, ui: &mut Ui<'_>, bar: usize, right: f32, config: &BarConfig) -> f32 {
        let now = unsafe { GetLocalTime() };
        ui.wake_in(until_next_tick(&now, config.show_seconds));
        let readings = Readings {
            clock: clock_text(&now, config),
            notifications: notifications::state().items.len(),
            battery: power::state(),
            sound: audio::state(),
            network: network::state(),
            open: popover::open_on(bar),
        };
        let (left, event) = draw(ui, right, &readings);
        match event {
            Some(Event::Open(panel, center)) => {
                super::toggle_panel(bar, panel, center * ui.scale());
            }
            Some(Event::Volume(steps)) => {
                if let Some(sound) = readings.sound {
                    audio::set_volume((sound.volume + steps * VOLUME_STEP).clamp(0.0, 1.0));
                    // Como nas teclas de volume: aumentar tira do mudo.
                    if sound.muted && steps > 0.0 {
                        audio::set_muted(false);
                    }
                }
            }
            None => {}
        }
        left
    }
}

fn draw(ui: &mut Ui<'_>, right: f32, readings: &Readings) -> (f32, Option<Event>) {
    let mut event = None;
    let mut edge = right;
    let height = ui.height() - 6.0;
    // Reserva o próximo espaço à esquerda.
    let mut slot = |width: f32| {
        edge -= width + 2.0;
        Rect::new(edge + 2.0, 3.0, width, height)
    };
    let button = |ui: &Ui<'_>, area: Rect, panel: Panel, event: &mut Option<Event>| {
        if readings.open == Some(panel) {
            ui.fill(area, 5.0, ui.theme.hover);
        }
        if ui.hot(area, 5.0) {
            *event = Some(Event::Open(panel, area.x + area.w / 2.0));
        }
        label::name(ui, area, panel_name(panel));
    };
    let centered = Style { align: Align::Center, ..ui.style(13.0) };

    let width = ui.measure(&readings.clock, centered, 400.0).0.ceil() + 16.0;
    let area = slot(width);
    button(ui, area, Panel::Calendar, &mut event);
    ui.text(area, &readings.clock, centered);

    let area = slot(30.0);
    button(ui, area, Panel::Notifications, &mut event);
    ui.glyph(area, '\u{EA8F}', 14.0, ui.theme.text);
    if readings.notifications > 0 {
        ui.fill(Rect::new(area.x + 18.0, area.y + 3.0, 7.0, 7.0), 3.5, ui.theme.accent);
    }

    let area = slot(30.0);
    button(ui, area, Panel::Control, &mut event);
    control_center_symbol(ui, area);

    if let Some(battery) = readings.battery {
        let percent = format!("{}%", battery.percent);
        let style = ui.style(12.0);
        let text = ui.measure(&percent, style, 100.0).0.ceil();
        let area = slot(text + 36.0);
        ui.text(Rect::new(area.x + 6.0, area.y, text, area.h), &percent, style);
        label::name(ui, area, "Bateria");
        let icon = Rect::new(area.x + 10.0 + text, area.y, 22.0, area.h);
        ui.glyph(icon, battery_glyph(battery), 17.0, ui.theme.text);
    }

    if let Some(sound) = &readings.sound {
        let area = slot(28.0);
        button(ui, area, Panel::Sound, &mut event);
        ui.glyph(area, volume_glyph(sound), 15.0, ui.theme.text);
        let steps = ui.wheel(area);
        if steps != 0.0 {
            event = Some(Event::Volume(steps));
        }
    }

    let area = slot(28.0);
    button(ui, area, Panel::Network, &mut event);
    network_symbol(ui, area, &readings.network);

    (area.x - 8.0, event)
}

fn panel_name(panel: Panel) -> &'static str {
    match panel {
        Panel::Calendar => "Calendário",
        Panel::Notifications => "Notificações",
        Panel::Control => "Central de Controle",
        Panel::Sound => "Som",
        Panel::Network => "Rede",
        Panel::System | Panel::DockMenu => "",
    }
}

/// Duas chaves, uma desligada e outra ligada.
fn control_center_symbol(ui: &Ui<'_>, area: Rect) {
    let (x, y) = (area.x + (area.w - 15.0) / 2.0, area.y + (area.h - 14.0) / 2.0);
    let text = ui.theme.text;
    ui.stroke(Rect::new(x + 0.5, y + 0.5, 14.0, 5.0), 2.5, 1.0, text);
    ui.fill(Rect::new(x, y, 6.0, 6.0), 3.0, text);
    ui.fill(Rect::new(x, y + 8.0, 15.0, 6.0), 3.0, text);
    ui.fill(Rect::new(x + 10.0, y + 9.0, 4.0, 4.0), 2.0, ui.theme.bar);
}

fn network_symbol(ui: &Ui<'_>, area: Rect, network: &network::State) {
    const WIFI: char = '\u{E701}';
    let (text, dim) = (ui.theme.text, ui.theme.text_dim);
    // Os arcos ficam na parte de baixo do símbolo; sobe para alinhar com os vizinhos.
    let raised = Rect { y: area.y - 1.5, ..area };
    match &network.connection {
        Connection::Ethernet => ui.glyph(area, '\u{E839}', 15.0, text),
        Connection::Wifi { bars, .. } => {
            // O desenho inteiro apagado por baixo mostra quanto falta de sinal.
            ui.glyph(raised, WIFI, 15.0, dim);
            let strength = match bars {
                0 | 1 => '\u{E872}',
                2 => '\u{E873}',
                3 => '\u{E874}',
                _ => WIFI,
            };
            ui.glyph(raised, strength, 15.0, text);
        }
        // Com um X: sem Wi-Fi ou sem rede com fio.
        Connection::Offline if network.wifi.is_some() => ui.glyph(raised, '\u{EB5E}', 15.0, text),
        Connection::Offline => ui.glyph(area, '\u{EB55}', 15.0, text),
    }
}

pub fn volume_glyph(sound: &audio::State) -> char {
    match sound.volume {
        _ if sound.muted => '\u{E74F}',
        v if v <= 0.0 => '\u{E992}',
        v if v < 0.34 => '\u{E993}',
        v if v < 0.67 => '\u{E994}',
        _ => '\u{E995}',
    }
}

/// A fonte tem onze níveis, com e sem o raio de carregando.
fn battery_glyph(battery: Battery) -> char {
    let level = u32::from(battery.percent.min(100) + 5) / 10;
    let code = match (battery.charging, level) {
        (false, 10) => 0xE83F,
        (false, _) => 0xE850 + level,
        (true, 10) => 0xEA93,
        (true, _) => 0xE85A + level,
    };
    char::from_u32(code).unwrap_or(' ')
}

/// "sáb., 26 de dez. 14:32"
fn clock_text(time: &SYSTEMTIME, config: &BarConfig) -> String {
    const WEEKDAYS: [&str; 7] = ["dom.", "seg.", "ter.", "qua.", "qui.", "sex.", "sáb."];
    const MONTHS: [&str; 12] =
        ["jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.", "dez."];
    let mut text = String::new();
    if config.show_date {
        let weekday = WEEKDAYS[usize::from(time.wDayOfWeek) % 7];
        let month = MONTHS[usize::from(time.wMonth.max(1) - 1) % 12];
        text = format!("{weekday}, {} de {month} ", time.wDay);
    }
    text += &format!("{:02}:{:02}", time.wHour, time.wMinute);
    if config.show_seconds {
        text += &format!(":{:02}", time.wSecond);
    }
    text
}

/// Tempo até o relógio mudar: a próxima virada de minuto ou de segundo.
fn until_next_tick(time: &SYSTEMTIME, seconds: bool) -> Duration {
    let (period, passed) = if seconds { (1_000, 0) } else { (60_000, u64::from(time.wSecond) * 1_000) };
    Duration::from_millis(period - (passed + u64::from(time.wMilliseconds)).min(period - 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Input, View, snapshot};

    /// A barra inteira com dados fixos, nos dois lados.
    struct Screen(Readings);

    impl View for Screen {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.fill(Rect::new(0.0, 0.0, ui.width(), ui.height()), 0.0, ui.theme.bar);
            crate::bar::left::draw(ui, "Explorador de Arquivos", false);
            draw(ui, ui.width() - 8.0, &self.0);
        }
    }

    fn readings() -> Readings {
        let wifi = Connection::Wifi { name: "Casa".into(), bars: 2 };
        Readings {
            clock: clock_text(&saturday(), &BarConfig::default()),
            notifications: 3,
            battery: Some(Battery { percent: 76, charging: false }),
            sound: Some(audio::State { volume: 0.5, muted: false, device: String::new() }),
            network: network::State { connection: wifi, wifi: Some(true) },
            open: None,
        }
    }

    /// Grava `target/snapshots/bar-*.png` para conferência visual.
    #[test]
    fn screens() {
        let folder = std::path::Path::new("target/snapshots");
        std::fs::create_dir_all(folder).unwrap();
        let ethernet = network::State { connection: Connection::Ethernet, wifi: None };
        let offline = network::State { connection: Connection::Offline, wifi: Some(true) };
        let muted = audio::State { volume: 0.5, muted: true, device: String::new() };
        let variants = [
            ("full", readings()),
            ("desktop", Readings { notifications: 0, battery: None, network: ethernet, ..readings() }),
            (
                "offline",
                Readings {
                    battery: Some(Battery { percent: 100, charging: true }),
                    sound: Some(muted),
                    network: offline,
                    ..readings()
                },
            ),
        ];
        for (name, data) in variants {
            let mut view = Screen(data);
            for dark in [true, false] {
                let path = folder.join(format!("bar-{name}-{}.png", if dark { "dark" } else { "light" }));
                snapshot(&mut view, (600.0, 28.0), dark, &[], &path);
            }
        }
    }

    /// Cada botão pede o painel certo e a roda sobre o som pede volume.
    #[test]
    fn mouse_reaches_each_item() {
        struct Probe(Readings, Vec<Event>);
        impl View for Probe {
            fn ui(&mut self, ui: &mut Ui<'_>) {
                self.1.extend(draw(ui, ui.width() - 8.0, &self.0).1);
            }
        }
        let folder = std::path::Path::new("target/snapshots");
        std::fs::create_dir_all(folder).unwrap();
        let path = folder.join("bar-probe.png");
        let mut view = Probe(readings(), Vec::new());
        // Varre a barra da direita para a esquerda, anotando a ordem dos painéis.
        let clicks: Vec<Input> = (0..600)
            .rev()
            .step_by(4)
            .map(|x| {
                let at = Some((x as f32, 14.0));
                Input { cursor: at, press: at, released: true, ..Default::default() }
            })
            .collect();
        snapshot(&mut view, (600.0, 28.0), true, &clicks, &path);
        let mut panels: Vec<(Panel, i32)> = view
            .1
            .iter()
            .filter_map(|event| match event {
                Event::Open(panel, center) => Some((*panel, *center as i32)),
                Event::Volume(_) => None,
            })
            .collect();
        panels.dedup();
        let order: Vec<Panel> = panels.iter().map(|(panel, _)| *panel).collect();
        use Panel::{Calendar, Control, Network, Notifications, Sound};
        assert_eq!(order, [Calendar, Notifications, Control, Sound, Network]);

        view.1.clear();
        let sound = panels[3].1 as f32;
        let wheel = Input { cursor: Some((sound, 14.0)), wheel: -1.0, ..Default::default() };
        snapshot(&mut view, (600.0, 28.0), true, &[wheel], &path);
        assert_eq!(view.1, [Event::Volume(-1.0)]);
        std::fs::remove_file(path).unwrap();
    }

    fn saturday() -> SYSTEMTIME {
        SYSTEMTIME {
            wYear: 2026,
            wMonth: 12,
            wDayOfWeek: 6,
            wDay: 26,
            wHour: 14,
            wMinute: 32,
            wSecond: 7,
            wMilliseconds: 250,
        }
    }

    #[test]
    fn clock_follows_config() {
        let mut config = BarConfig::default();
        assert_eq!(clock_text(&saturday(), &config), "sáb., 26 de dez. 14:32");
        config.show_seconds = true;
        assert_eq!(clock_text(&saturday(), &config), "sáb., 26 de dez. 14:32:07");
        config.show_date = false;
        assert_eq!(clock_text(&saturday(), &config), "14:32:07");
    }

    #[test]
    fn clock_waits_for_next_change() {
        assert_eq!(until_next_tick(&saturday(), false), Duration::from_millis(52_750));
        assert_eq!(until_next_tick(&saturday(), true), Duration::from_millis(750));
        let last = SYSTEMTIME { wSecond: 59, wMilliseconds: 999, ..saturday() };
        assert_eq!(until_next_tick(&last, false), Duration::from_millis(1));
        // Segundo bissexto não pode gerar espera negativa.
        let leap = SYSTEMTIME { wSecond: 60, ..saturday() };
        assert_eq!(until_next_tick(&leap, false), Duration::from_millis(1));
    }

    #[test]
    fn symbols_follow_levels() {
        let battery = |percent, charging| battery_glyph(Battery { percent, charging });
        assert_eq!(battery(0, false), '\u{E850}');
        assert_eq!(battery(54, false), '\u{E855}');
        assert_eq!(battery(100, false), '\u{E83F}');
        assert_eq!(battery(94, true), '\u{E863}');
        assert_eq!(battery(100, true), '\u{EA93}');
        let sound = |volume, muted| volume_glyph(&audio::State { volume, muted, device: String::new() });
        assert_eq!(sound(0.8, true), '\u{E74F}');
        assert_eq!(sound(0.0, false), '\u{E992}');
        assert_eq!(sound(0.2, false), '\u{E993}');
        assert_eq!(sound(1.0, false), '\u{E995}');
    }
}
