//! Ilha no centro de cada barra superior: música, notificações e volume.

mod motion;

use crate::{
    platform::{
        audio, media,
        notifications::{self, Access, Notification},
        toast::{self, Part, Toast},
    },
    popover::{
        self, Panel,
        control_center::{self, Action},
    },
    ui::{self, Align, Kind, Rect, Style, Theme, Ui, View},
};
use motion::Spring;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    mem::discriminant,
    time::{Duration, Instant},
};
use windows::Win32::Foundation::{HWND, RECT};

/// Janela onde a ilha cresce. O que sobra é transparente e deixa os cliques passarem.
const CANVAS: (f32, f32) = (400.0, 160.0);
/// Distância do topo da tela e altura dentro da barra.
const TOP: f32 = 3.0;
const PILL: f32 = 22.0;
/// Altura do texto de uma notificação e de cada linha com botões ou resposta abaixo dele.
const ALERT: f32 = 64.0;
const ROW: f32 = 36.0;

const ALERT_TIME: Duration = Duration::from_secs(5);
/// Tempo que a notificação ainda fica depois que o mouse sai dela.
const ALERT_HOLD: Duration = Duration::from_millis(1500);
const VOLUME_TIME: Duration = Duration::from_millis(1500);
/// Tempo que a música pausada continua na ilha.
const PAUSED_TIME: Duration = Duration::from_secs(8);
/// Tempo até os controles fecharem depois que o mouse sai deles.
const PLAYER_HOLD: Duration = Duration::from_millis(900);
/// Tempo que o indicador de som leva para começar a se mexer ou parar.
const BARS_TIME: f32 = 0.35;
const FADE_DELAY: f32 = 0.06;
const FADE_TIME: f32 = 0.16;

thread_local! {
    /// A janela da ilha de cada barra.
    static WINDOWS: RefCell<HashMap<usize, Window>> = RefCell::default();
}

#[derive(Clone, Copy)]
struct Window {
    hwnd: HWND,
    shown: bool,
    /// Estava escondida: o que mudou nesse tempo já não é novidade.
    stale: bool,
}

/// Acompanha uma barra: `bounds` é o retângulo dela na tela e a escala do monitor.
pub fn follow(index: usize, bounds: Option<(RECT, f32)>, visible: bool) {
    let known = WINDOWS.with_borrow(|windows| windows.get(&index).copied());
    let Window { hwnd, shown, stale } = match known {
        Some(window) => window,
        None if !visible => return,
        None => match ui::create(Kind::Overlay, Box::new(Island::new(index, Instant::now()))) {
            Ok(hwnd) => Window { hwnd, shown: false, stale: true },
            Err(error) => return eprintln!("ilha não criada: {error}"),
        },
    };
    let window = Window { hwnd, shown: visible, stale: stale || visible != shown };
    WINDOWS.with_borrow_mut(|windows| windows.insert(index, window));
    if let Some((bar, scale)) = bounds {
        let (width, height) = ((CANVAS.0 * scale).round() as i32, (CANVAS.1 * scale).round() as i32);
        let left = (bar.left + bar.right - width) / 2;
        let rect = RECT { left, top: bar.top, right: left + width, bottom: bar.top + height };
        ui::set_bounds(hwnd, rect, scale);
    }
    if visible != shown {
        ui::show(hwnd, visible);
    }
}

fn take_stale(index: usize) -> bool {
    WINDOWS.with_borrow_mut(|windows| {
        windows.get_mut(&index).is_some_and(|window| std::mem::take(&mut window.stale))
    })
}

/// O que a ilha mostra.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Show {
    Idle,
    Music,
    /// Controles da música, abertos com um clique.
    Player,
    Volume,
    /// `rows`: linhas com resposta e botões.
    Alert {
        rows: u8,
    },
}

impl Show {
    fn size(self) -> (f32, f32) {
        match self {
            Show::Idle => (96.0, PILL),
            Show::Music => (140.0, PILL),
            Show::Volume => (210.0, PILL),
            Show::Alert { rows } => (360.0, ALERT + ROW * f32::from(rows)),
            Show::Player => (340.0, 112.0),
        }
    }
}

/// O que os serviços informam a cada quadro.
#[derive(Clone)]
struct Data {
    track: Option<media::Track>,
    sound: Option<audio::State>,
    notifications: notifications::State,
    /// Painel aberto: ele já mostra o que a ilha mostraria.
    volume_open: bool,
    notifications_open: bool,
    toasts: toast::State,
}

impl Data {
    fn read() -> Self {
        Self {
            track: media::state(),
            sound: audio::state(),
            notifications: notifications::state(),
            volume_open: popover::is_open(Panel::Sound) || popover::is_open(Panel::Control),
            notifications_open: popover::is_open(Panel::Notifications),
            toasts: toast::state(),
        }
    }
}

enum Request {
    Media(Action),
    Open(Notification),
    Press(Notification, Part),
}

struct Island {
    /// A barra em que ela fica.
    bar: usize,
    sound: Option<audio::State>,
    volume_until: Option<Instant>,
    /// Notificações já vistas. Vazio até a primeira leitura, que não é novidade.
    seen: Option<HashSet<u32>>,
    alert: Option<Notification>,
    /// Só começa a contar quando ela aparece.
    alert_until: Option<Instant>,
    /// Botões e resposta da notificação. Com eles, ela fica enquanto o aviso do Windows durar.
    actions: Option<Toast>,
    /// Já respondida ou fechada; o aviso do Windows demora um instante para sair.
    answered: Option<u32>,
    playing: bool,
    /// Movimento do indicador de som, de 0 (parado) a 1.
    beat: f32,
    paused_at: Option<Instant>,
    player: bool,
    player_left: Option<Instant>,
    art_key: String,
    show: Show,
    shown_at: Instant,
    width: Spring,
    height: Spring,
    last_frame: Instant,
    started: Instant,
}

impl Island {
    fn new(bar: usize, now: Instant) -> Self {
        let (width, height) = Show::Idle.size();
        Self {
            bar,
            sound: None,
            volume_until: None,
            seen: None,
            alert: None,
            alert_until: None,
            actions: None,
            answered: None,
            playing: false,
            beat: 0.0,
            paused_at: None,
            player: false,
            player_left: None,
            art_key: String::new(),
            show: Show::Idle,
            shown_at: now,
            width: Spring::new(width),
            height: Spring::new(height),
            last_frame: now,
            started: now,
        }
    }

    /// Procura novidades. Com `stale`, só toma nota do estado atual.
    fn update(&mut self, data: &Data, now: Instant, stale: bool) {
        let playing = data.track.as_ref().is_some_and(|track| track.playing);
        if playing || stale {
            self.paused_at = None;
        } else if self.playing {
            self.paused_at = Some(now);
        }
        self.playing = playing;
        self.player &= data.track.is_some() && !stale;

        // Trocar de saída muda o volume sem ninguém ter mexido nele.
        let changed = match (&self.sound, &data.sound) {
            (Some(old), Some(new)) => old.device == new.device && old != new,
            _ => false,
        };
        if data.volume_open || stale {
            self.volume_until = None;
        } else if changed {
            self.volume_until = Some(now + VOLUME_TIME);
        }
        self.sound.clone_from(&data.sound);

        self.update_alert(data, stale);
    }

    fn update_alert(&mut self, data: &Data, stale: bool) {
        let items = &data.notifications.items;
        let actions = |item: &Notification| data.toasts.find(item).filter(|toast| toast.has_actions());
        if self.answered.is_some_and(|id| !items.iter().any(|item| item.id == id && actions(item).is_some()))
        {
            self.answered = None;
        }
        // Respondida, vencida ou fechada em outro lugar.
        if self.actions.is_some() && self.alert.as_ref().and_then(actions).is_none() {
            self.alert = None;
        }
        let typing =
            self.actions.as_ref().and_then(|toast| toast.field.as_ref()).is_some_and(|field| field.focused);
        if data.notifications.access == Access::Allowed {
            let first = self.seen.is_none();
            let seen = self.seen.get_or_insert_default();
            // Da mais nova para a mais antiga: várias de uma vez mostram só a última.
            let new = items.iter().find(|item| !seen.contains(&item.id)).cloned();
            seen.extend(items.iter().map(|item| item.id));
            if new.is_some() && !first && !(typing && self.alert.is_some()) {
                (self.alert, self.alert_until) = (new, None);
            }
        }
        let on_windows = |item: &Notification| data.toasts.visible && data.toasts.find(item).is_some();
        let on_panel = |item: &Notification| data.notifications_open && actions(item).is_none();
        if stale || self.alert.as_ref().is_some_and(|item| on_windows(item) || on_panel(item)) {
            self.alert = None;
        }
        // Uma chamada ou lembrete volta depois da notificação que passou na frente.
        if self.alert.is_none() && !data.toasts.visible {
            let waiting = |item: &&Notification| self.answered != Some(item.id) && actions(item).is_some();
            (self.alert, self.alert_until) = (items.iter().find(waiting).cloned(), None);
        }
        self.actions = self.alert.as_ref().and_then(actions).cloned();
    }

    /// Escolhe o que mostrar e por quanto tempo.
    fn choose(&mut self, data: &Data, now: Instant, hovered: bool) -> Show {
        if self.player {
            if hovered {
                self.player_left = None;
            } else if now >= *self.player_left.get_or_insert(now) + PLAYER_HOLD {
                self.player = false;
            }
        }
        if self.player {
            return Show::Player;
        }
        self.player_left = None;
        if let Some(toast) = &self.actions {
            let rows = u8::from(toast.field.is_some()) + u8::from(!toast.buttons.is_empty());
            return Show::Alert { rows };
        }
        if self.alert.is_some() {
            let until = self.alert_until.get_or_insert(now + ALERT_TIME);
            if hovered && matches!(self.show, Show::Alert { .. }) {
                *until = (*until).max(now + ALERT_HOLD);
            }
            if now < *until {
                return Show::Alert { rows: 0 };
            }
            self.alert = None;
        }
        self.volume_until = self.volume_until.filter(|&until| now < until && data.sound.is_some());
        if self.volume_until.is_some() {
            return Show::Volume;
        }
        self.paused_at = self.paused_at.filter(|&at| now < at + PAUSED_TIME);
        if data.track.is_some() && (self.playing || self.paused_at.is_some()) {
            return Show::Music;
        }
        Show::Idle
    }

    /// Tamanho da parte visível da janela. Precisa cobrir a forma desenhada, que cresce sob o
    /// mouse: o que passa disso é cortado reto.
    fn reach(&self, moving: bool) -> (f32, f32) {
        let (width, height) = self.show.size();
        // Em movimento, sobra espaço para a mola passar do ponto.
        let (x, y) = if moving { (24.0, 12.0) } else { (0.0, 0.0) };
        (self.width.value.max(width) + x, self.height.value.max(height) + y)
    }

    /// Quando o que está na tela deixa de valer.
    fn deadline(&self) -> Option<Instant> {
        match self.show {
            Show::Player => self.player_left.map(|at| at + PLAYER_HOLD),
            Show::Alert { .. } => self.alert_until.filter(|_| self.actions.is_none()),
            Show::Volume => self.volume_until,
            Show::Music => self.paused_at.map(|at| at + PAUSED_TIME),
            Show::Idle => None,
        }
    }

    /// Só desenha e troca o próprio estado: devolve o que o usuário pediu.
    fn draw(&mut self, ui: &mut Ui<'_>, data: &Data, now: Instant) -> Option<Request> {
        // Preta nos dois temas.
        ui.theme = Theme::new(true);
        let center = ui.width() / 2.0;
        // Vai até o topo da tela, para o mouse encostado nele também acertar.
        let area = |(width, height): (f32, f32)| Rect::new(center - width / 2.0, 0.0, width, TOP + height);
        let hovered = ui.hovered(area(self.show.size()));

        let show = self.choose(data, now, hovered);
        // Os botões podem chegar um instante depois do texto: não é motivo para ele piscar.
        if discriminant(&show) != discriminant(&std::mem::replace(&mut self.show, show)) {
            self.shown_at = now;
        }
        let size = show.size();
        let clickable = data.track.is_some() && matches!(show, Show::Idle | Show::Music);
        let grown = if hovered && clickable { 10.0 } else { 0.0 };
        // Parada, a ilha não desenha: o tempo desde o último quadro não conta como movimento.
        let elapsed = (now - self.last_frame).min(Duration::from_millis(17));
        self.last_frame = now;
        let mut moving = self.width.step(size.0 + grown, elapsed);
        moving |= self.height.step(size.1, elapsed);
        let beat = if self.playing { 1.0 } else { 0.0 };
        let step = elapsed.as_secs_f32() / BARS_TIME;
        self.beat += (beat - self.beat).clamp(-step, step);

        let (width, height) = (self.width.value, self.height.value);
        let shape = Rect::new(center - width / 2.0, TOP, width, height);
        ui.fill(shape, (height / 2.0).min(24.0), crate::render::color(0.0, 0.0, 0.0, 1.0));

        let mut request = None;
        let clicked = ui.clicked(area(size));
        let content = Rect::new(center - size.0 / 2.0, TOP, size.0, size.1);
        let visible = ((now - self.shown_at).as_secs_f32() - FADE_DELAY) / FADE_TIME;
        ui.faded(shape, visible.clamp(0.0, 1.0), |ui| match show {
            Show::Idle => {}
            Show::Music => {
                if let Some(track) = &data.track {
                    self.music(ui, content, track, now);
                }
            }
            Show::Player => {
                if let Some(track) = &data.track {
                    let mut actions = Vec::new();
                    control_center::now_playing(ui, content.inset(4.0), track, &mut actions);
                    request = actions.pop().map(Request::Media);
                }
            }
            Show::Volume => {
                if let Some(sound) = &data.sound {
                    volume(ui, content, sound);
                }
            }
            Show::Alert { .. } => {
                if let Some(alert) = &self.alert {
                    let text = Rect { h: ALERT, ..content };
                    notification(ui, text, alert, self.actions.is_some());
                    let part = self.actions.as_ref().and_then(|toast| actions(ui, content, toast));
                    request = part.map(|part| Request::Press(alert.clone(), part));
                }
            }
        });
        if clicked && request.is_none() {
            match show {
                Show::Idle | Show::Music => self.player = data.track.is_some(),
                Show::Player => self.player = false,
                // Entre os botões, um clique errado não pode abrir o programa.
                Show::Alert { .. } if ui.clicked(area((size.0, ALERT))) => {
                    self.answered = self.alert.as_ref().map(|alert| alert.id);
                    self.actions = None;
                    request = self.alert.take().map(Request::Open);
                }
                Show::Alert { .. } => {}
                Show::Volume => {}
            }
        }

        if let Some(Request::Press(alert, part)) = &request
            && *part != Part::Field
        {
            self.answered = Some(alert.id);
            (self.alert, self.actions) = (None, None);
            // Volta a encolher já no próximo quadro.
            ui.animate();
        }

        ui.set_region(area(self.reach(moving)));
        if moving || (visible < 1.0 && show != Show::Idle) {
            ui.animate();
        }
        if show == Show::Music && self.beat > 0.0 {
            ui.animate();
        }
        if let Some(deadline) = self.deadline() {
            // O temporizador do Windows pode chegar um pouco antes.
            ui.wake_in(deadline.saturating_duration_since(now) + Duration::from_millis(5));
        }
        request
    }

    fn music(&self, ui: &Ui<'_>, area: Rect, track: &media::Track, now: Instant) {
        control_center::cover(ui, Rect::new(area.x + 9.0, area.y + 3.0, 16.0, 16.0), track);
        let levels = motion::levels((now - self.started).as_secs_f32(), self.beat);
        let mut x = area.right() - 27.0;
        for level in levels {
            let height = 13.0 * level;
            ui.fill(Rect::new(x, area.y + (area.h - height) / 2.0, 2.5, height), 1.25, ui.theme.text);
            x += 4.5;
        }
    }
}

impl View for Island {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let (data, now) = (Data::read(), Instant::now());
        self.update(&data, now, take_stale(self.bar));
        // Sem isto, a placa de vídeo guardaria a capa de cada música do dia.
        let art_key = data.track.as_ref().map(|track| track.art_key.as_str()).unwrap_or_default();
        if art_key != self.art_key {
            crate::render::forget_image(&self.art_key);
            self.art_key = art_key.to_owned();
        }
        match self.draw(ui, &data, now) {
            Some(Request::Media(action)) => control_center::perform(action),
            Some(Request::Open(item)) => toast::open(&item),
            Some(Request::Press(item, part)) => toast::press(&item, part),
            None => {}
        }
    }
}

fn volume(ui: &Ui<'_>, area: Rect, sound: &audio::State) {
    let (text, dim) = (ui.theme.text, ui.theme.text_dim);
    let glyph = Rect::new(area.x + 8.0, area.y, 20.0, area.h);
    ui.glyph(glyph, crate::bar::volume_glyph(sound), 13.0, text);
    let track = Rect::new(area.x + 34.0, area.y + area.h / 2.0 - 2.5, area.w - 80.0, 5.0);
    ui.fill(track, 2.5, ui.theme.hover);
    let level = track.w * sound.volume;
    if level > 0.0 {
        let filled = Rect { w: level.max(track.h), ..track };
        ui.fill(filled, 2.5, if sound.muted { dim } else { text });
    }
    let style = Style { align: Align::Right, color: dim, ..ui.style(11.5) };
    let label = format!("{:.0}%", sound.volume * 100.0);
    ui.text(Rect::new(area.right() - 46.0, area.y, 36.0, area.h), &label, style);
}

/// O x de fechar, só nas que não saem sozinhas.
fn close_button(area: Rect) -> Rect {
    Rect::new(area.right() - 34.0, area.y + 12.0, 20.0, 20.0)
}

/// Resposta e botões, abaixo do texto. Devolve o que foi clicado.
fn actions(ui: &mut Ui<'_>, area: Rect, toast: &Toast) -> Option<Part> {
    const GAP: f32 = 8.0;
    let mut part = None;
    let close = close_button(area);
    if ui.hot(close, 10.0) {
        part = Some(Part::Close);
    }
    ui.glyph(close, '\u{E8BB}', 9.0, ui.theme.text_dim);

    let mut row = Rect::new(area.x + 16.0, area.y + ALERT - 4.0, area.w - 32.0, ROW - GAP);
    if let Some(field) = &toast.field {
        let mut input = row;
        if let Some(enabled) = field.send {
            input.w -= row.h + GAP;
            let send = Rect::new(row.right() - row.h, row.y, row.h, row.h);
            if ui.round_toggle(send, '\u{E724}', enabled) && enabled {
                part = Some(Part::Send);
            }
        }
        if reply(ui, input, field) {
            part = Some(Part::Field);
        }
        row.y += ROW;
    }
    let count = toast.buttons.len() as f32;
    let width = (row.w - GAP * (count - 1.0)) / count;
    for (index, text) in toast.buttons.iter().enumerate() {
        let button = Rect { x: row.x + (width + GAP) * index as f32, w: width, ..row };
        if ui.button(button, text) {
            part = Some(Part::Button(index));
        }
    }
    part
}

/// Espelho do campo de resposta do Windows. Informa se foi clicado.
fn reply(ui: &mut Ui<'_>, area: Rect, field: &toast::Field) -> bool {
    let radius = area.h / 2.0;
    ui.fill(area, radius, ui.theme.card);
    let clicked = ui.hot(area, radius);
    if field.focused {
        ui.stroke(area.inset(0.75), radius - 0.75, 1.5, ui.theme.accent);
    }
    let style = ui.style(13.0);
    let inside = Rect { x: area.x + 12.0, w: area.w - 24.0, ..area };
    ui.clipped(inside, |ui| {
        let width = ui.measure(&field.text, style, 10_000.0).0;
        // Um texto comprido mostra o fim, onde se está escrevendo.
        let x = inside.x - (width + 3.0 - inside.w).max(0.0);
        if field.text.is_empty() {
            ui.text(inside, &field.hint, Style { color: ui.theme.text_dim, ..style });
        } else {
            ui.text(Rect { x, w: width + 10.0, ..inside }, &field.text, style);
        }
        if field.focused {
            ui.fill(Rect::new(x + width + 1.0, inside.y + 6.0, 1.5, inside.h - 12.0), 0.75, ui.theme.accent);
        }
    });
    clicked
}

fn notification(ui: &Ui<'_>, area: Rect, item: &Notification, closable: bool) {
    let icon = Rect::new(area.x + 16.0, area.y + 14.0, 36.0, 36.0);
    if !ui.image(icon, &item.icon_key, || item.icon.as_deref().cloned()) {
        ui.fill(icon, 9.0, ui.theme.hover);
        ui.glyph(icon, '\u{EA8F}', 17.0, ui.theme.text);
    }
    // Sem título ou sem texto, o nome do app ocupa o lugar.
    let (title, body) = match (item.title.as_str(), item.body.as_str()) {
        ("", body) => (item.app.as_str(), body),
        (title, "") => (title, item.app.as_str()),
        both => both,
    };
    let end = if closable { close_button(area).x - 6.0 } else { area.right() - 20.0 };
    let line = Rect::new(icon.right() + 12.0, area.y + 12.0, end - icon.right() - 12.0, 20.0);
    ui.text(line, title, Style { weight: 600, ..ui.style(13.0) });
    let body = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let style = Style { color: ui.theme.text_dim, ..ui.style(12.5) };
    ui.text(Rect { y: line.y + 20.0, ..line }, &body, style);
}

#[cfg(test)]
mod tests;
