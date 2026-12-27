//! Painel: Notificações.

use crate::{
    platform::{
        notifications::{self, Access, Notification, State},
        shell, toast,
    },
    popover,
    ui::{Align, Rect, Style, Ui, View},
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    Storage::FileSystem::FileTimeToLocalFileTime,
    System::Time::FileTimeToSystemTime,
};

pub const WIDTH: f32 = 340.0;

const MAX_HEIGHT: f32 = 560.0;
const HEADER: f32 = 44.0;
const MARGIN: f32 = 10.0;
const CARD_WIDTH: f32 = WIDTH - 2.0 * MARGIN;
const GAP: f32 = 8.0;
const ICON: f32 = 32.0;
/// Onde o texto começa dentro do cartão, à direita do ícone.
const TEXT_X: f32 = 2.0 * MARGIN + ICON;
const TEXT_WIDTH: f32 = CARD_WIDTH - TEXT_X - MARGIN;
const WHEEL_STEP: f32 = 60.0;
const BODY_LINES: f32 = 3.0;

#[derive(Debug, PartialEq)]
enum Action {
    Open(u32),
    Dismiss(u32),
    Clear,
    Settings,
}

#[derive(Default)]
pub struct Notifications {
    scroll: f32,
    refreshed: bool,
    /// A captura de tela termina sem cursor; isto mostra um cartão como se estivesse sob ele.
    #[cfg(test)]
    preview: Option<u32>,
}

impl View for Notifications {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        // O acesso pode ter sido dado nas configurações desde a última leitura.
        if !std::mem::replace(&mut self.refreshed, true) {
            notifications::refresh();
        }
        let state = notifications::state();
        match self.draw(ui, &state, SystemTime::now()) {
            Some(Action::Open(id)) => {
                if let Some(item) = state.items.iter().find(|item| item.id == id) {
                    toast::open(item);
                    popover::close();
                }
            }
            Some(Action::Dismiss(id)) => notifications::dismiss(id),
            Some(Action::Clear) => notifications::clear(),
            Some(Action::Settings) => shell::launch("ms-settings:privacy-notifications"),
            None => {}
        }
    }
}

impl Notifications {
    /// Só desenha: devolve o que o usuário pediu.
    fn draw(&mut self, ui: &mut Ui<'_>, state: &State, now: SystemTime) -> Option<Action> {
        let title = Style { weight: 600, ..ui.style(14.0) };
        ui.text(Rect::new(16.0, 10.0, 160.0, 24.0), "Notificações", title);

        if state.access != Access::Allowed {
            return self.no_access(ui);
        }
        if state.items.is_empty() {
            let area = Rect::new(MARGIN, HEADER, CARD_WIDTH, 64.0);
            let style = Style { align: Align::Center, color: ui.theme.text_dim, ..ui.style(13.0) };
            ui.text(area, "Nenhuma notificação", style);
            ui.set_height(area.bottom() + MARGIN);
            return None;
        }

        let mut action = None;
        if ui.button(Rect::new(WIDTH - MARGIN - 88.0, 10.0, 88.0, 24.0), "Limpar tudo") {
            action = Some(Action::Clear);
        }

        let heights: Vec<f32> = state.items.iter().map(|item| card_height(ui, item)).collect();
        let content = heights.iter().sum::<f32>() + GAP * (heights.len() - 1) as f32;
        let view = content.min(MAX_HEIGHT - HEADER - MARGIN);
        let wheel = ui.wheel(Rect::new(0.0, 0.0, WIDTH, ui.height()));
        self.scroll = (self.scroll - wheel * WHEEL_STEP).clamp(0.0, content - view);
        ui.set_height(HEADER + view + MARGIN);

        let list = Rect::new(MARGIN, HEADER, CARD_WIDTH, view);
        let mut y = list.y - self.scroll;
        ui.clipped(list, |ui| {
            for (item, &height) in state.items.iter().zip(&heights) {
                let area = Rect::new(MARGIN, y, CARD_WIDTH, height);
                y += height + GAP;
                if area.bottom() > list.y && area.y < list.bottom() {
                    action = self.card(ui, area, item, now).or(action.take());
                }
            }
        });
        if content > view {
            let thumb = view * view / content;
            let top = list.y + (view - thumb) * self.scroll / (content - view);
            ui.fill(Rect::new(WIDTH - 6.0, top, 3.0, thumb), 1.5, ui.theme.border);
        }
        // Mantém os tempos relativos em dia enquanto o painel está aberto.
        ui.wake_in(Duration::from_secs(30));
        action
    }

    fn no_access(&mut self, ui: &mut Ui<'_>) -> Option<Action> {
        let style = Style { align: Align::Center, color: ui.theme.text_dim, wrap: true, ..ui.style(13.0) };
        let text = "O Windows não deu a este programa acesso às notificações. \
                    Ative o acesso nas configurações de privacidade.";
        let width = CARD_WIDTH - 2.0 * MARGIN;
        let height = ui.measure(text, style, width).1;
        ui.text(Rect::new(2.0 * MARGIN, HEADER + 6.0, width, height), text, style);
        let button = Rect::new((WIDTH - 170.0) / 2.0, HEADER + height + 18.0, 170.0, 28.0);
        let clicked = ui.button(button, "Abrir configurações");
        ui.set_height(button.bottom() + 14.0);
        clicked.then_some(Action::Settings)
    }

    fn card(&self, ui: &mut Ui<'_>, area: Rect, item: &Notification, now: SystemTime) -> Option<Action> {
        ui.fill(area, 10.0, ui.theme.card);
        let hovered = ui.hovered(area);
        let clicked = ui.hot(area, 10.0);
        #[cfg(test)]
        let hovered = hovered || self.preview == Some(item.id);

        let icon = Rect::new(area.x + MARGIN, area.y + MARGIN, ICON, ICON);
        if !ui.image(icon, &item.icon_key, || item.icon.as_deref().cloned()) {
            ui.fill(icon, 8.0, ui.theme.hover);
            ui.glyph(icon, '\u{EA8F}', 16.0, ui.theme.text);
        }

        let (x, mut y) = (area.x + TEXT_X, area.y + 8.0);
        let small = Style { color: ui.theme.text_dim, ..ui.style(11.5) };
        ui.text(Rect::new(x, y, TEXT_WIDTH - 72.0, 16.0), &item.app, small);
        let mut dismissed = false;
        if hovered {
            let close = Rect::new(area.right() - 26.0, area.y + 6.0, 20.0, 20.0);
            ui.fill(close, 10.0, ui.theme.hover);
            dismissed = ui.hot(close, 10.0);
            ui.glyph(close, '\u{E8BB}', 8.0, ui.theme.text);
        } else {
            let time = Rect::new(area.right() - MARGIN - 70.0, y, 70.0, 16.0);
            ui.text(time, &age(item.time, now), Style { align: Align::Right, ..small });
        }
        y += 17.0;

        if !item.title.is_empty() {
            let style = Style { weight: 600, ..ui.style(13.0) };
            ui.text(Rect::new(x, y, TEXT_WIDTH, 18.0), &item.title.replace('\n', " "), style);
            y += 18.0;
        }
        if !item.body.is_empty() {
            let (style, height) = body(ui, item);
            ui.text(Rect::new(x, y, TEXT_WIDTH, height), &item.body, style);
        }
        if dismissed { Some(Action::Dismiss(item.id)) } else { clicked.then_some(Action::Open(item.id)) }
    }
}

/// Estilo e altura do corpo, limitado a três linhas; o resto vira reticências.
fn body(ui: &Ui<'_>, item: &Notification) -> (Style, f32) {
    let style = Style { wrap: true, ..ui.style(12.5) };
    let line = ui.measure("Ag", style, TEXT_WIDTH).1;
    let full = ui.measure(&item.body, style, TEXT_WIDTH).1;
    // A folga evita que a última linha suma por arredondamento.
    (style, full.min(line * BODY_LINES) + 0.5)
}

fn card_height(ui: &Ui<'_>, item: &Notification) -> f32 {
    let title = if item.title.is_empty() { 0.0 } else { 18.0 };
    let body = if item.body.is_empty() { 0.0 } else { body(ui, item).1 };
    (8.0 + 17.0 + title + body + 9.0).ceil().max(ICON + 2.0 * MARGIN)
}

// --- Tempo ---

/// Dia, contado desde 1601, e data no fuso local.
fn local_date(time: SystemTime) -> (i64, u16, u16) {
    const UNIX: u64 = 116_444_736_000_000_000;
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let ticks = UNIX + (since.as_nanos() / 100) as u64;
    let utc = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut local, mut date) = (FILETIME::default(), SYSTEMTIME::default());
    unsafe {
        if FileTimeToLocalFileTime(&utc, &mut local).is_err() {
            local = utc;
        }
        let _ = FileTimeToSystemTime(&local, &mut date);
    }
    let ticks = (local.dwHighDateTime as u64) << 32 | local.dwLowDateTime as u64;
    ((ticks / 864_000_000_000) as i64, date.wDay, date.wMonth)
}

fn age(time: SystemTime, now: SystemTime) -> String {
    let (then, day, month) = local_date(time);
    let seconds = now.duration_since(time).unwrap_or_default().as_secs();
    relative(seconds, local_date(now).0 - then, (day, month))
}

/// `days`: quantas viradas de dia houve; `date`: dia e mês da notificação.
fn relative(seconds: u64, days: i64, (day, month): (u16, u16)) -> String {
    match (seconds, days) {
        (..60, _) => "agora".into(),
        (..3600, _) => format!("há {} min", seconds / 60),
        (_, ..=0) => format!("há {} h", seconds / 3600),
        (_, 1) => "ontem".into(),
        (_, ..7) => format!("há {days} dias"),
        _ => format!("{day:02}/{month:02}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        platform::shell::IconPixels,
        ui::{Input, snapshot},
    };
    use std::sync::Arc;

    #[test]
    fn relative_time() {
        let date = (5, 3);
        assert_eq!(relative(0, 0, date), "agora");
        assert_eq!(relative(59, 0, date), "agora");
        assert_eq!(relative(5 * 60 + 10, 0, date), "há 5 min");
        // Passou da meia-noite há pouco: os minutos ainda dizem mais.
        assert_eq!(relative(20 * 60, 1, date), "há 20 min");
        assert_eq!(relative(3 * 3600, 0, date), "há 3 h");
        assert_eq!(relative(3 * 3600, 1, date), "ontem");
        assert_eq!(relative(47 * 3600, 2, date), "há 2 dias");
        assert_eq!(relative(8 * 86400, 8, date), "05/03");
    }

    #[test]
    fn days_are_counted_in_local_time() {
        let now = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let day = Duration::from_secs(86_400);
        assert_eq!(local_date(now).0 - local_date(now - day * 3).0, 3);
        assert_eq!(age(now + day, now), "agora");
    }

    struct Screen {
        panel: Notifications,
        state: State,
        now: SystemTime,
        actions: Vec<Action>,
    }

    impl View for Screen {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.actions.extend(self.panel.draw(ui, &self.state, self.now));
        }
    }

    fn icon(color: [u8; 3]) -> IconPixels {
        let data = (0..64 * 64)
            .flat_map(|i| {
                let (x, y) = ((i % 64) as f32 - 31.5, (i / 64) as f32 - 31.5);
                let corner = (x.abs() - 18.0).max(0.0).hypot((y.abs() - 18.0).max(0.0));
                let cover = (13.5 - corner).clamp(0.0, 1.0);
                let part = |c: u8| (c as f32 * cover) as u8;
                [part(color[0]), part(color[1]), part(color[2]), (255.0 * cover) as u8]
            })
            .collect();
        IconPixels { width: 64, height: 64, data }
    }

    fn sample(id: u32, age: u64, now: SystemTime) -> Notification {
        let (app, title, body) = match id % 4 {
            0 => ("Correio", "Reunião confirmada", "Sala 2, às quinze horas."),
            1 => (
                "Mensagens",
                "Um título bem comprido que não cabe inteiro em uma única linha do cartão",
                "Este corpo é propositalmente longo para ocupar mais de três linhas dentro do cartão: \
                 ele continua falando sobre nada em especial, repete a ideia com outras palavras e \
                 só termina bem depois do ponto em que as reticências devem aparecer na tela.",
            ),
            2 => ("Aplicativo sem ícone", "Só um título", ""),
            _ => ("Calendário", "Lembrete", "Primeira linha\nSegunda linha"),
        };
        let colors = [[230, 140, 30], [80, 180, 60], [0, 0, 0], [60, 70, 230]];
        Notification {
            id,
            app: app.into(),
            aumid: String::new(),
            title: title.into(),
            body: body.into(),
            time: now - Duration::from_secs(age),
            icon_key: format!("teste-notificacao:{}", id % 4),
            icon: (id % 4 != 2).then(|| Arc::new(icon(colors[id as usize % 4]))),
        }
    }

    /// Grava `target/snapshots/notificacoes-*.png`. Nenhuma ação é executada.
    #[test]
    fn panel() {
        let folder = std::path::Path::new("target/snapshots");
        std::fs::create_dir_all(folder).unwrap();
        let now = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let ages = [10, 300, 7200, 90_000, 260_000, 900_000];
        let items: Vec<_> = (0..6).map(|i| sample(i, ages[i as usize], now)).collect();
        for dark in [true, false] {
            let theme = if dark { "dark" } else { "light" };
            let shot = |name: &str, access, items: &[Notification], height, events: &[Input], preview| {
                let mut screen = Screen {
                    panel: Notifications { preview, ..Default::default() },
                    state: State { access, items: items.to_vec() },
                    now,
                    actions: Vec::new(),
                };
                let path = folder.join(format!("notificacoes-{name}-{theme}.png"));
                let used = snapshot(&mut screen, (WIDTH, height), dark, events, &path);
                (screen, used)
            };
            let (_, full) = shot("cheio", Access::Allowed, &items, MAX_HEIGHT, &[], Some(1));
            assert_eq!(full, MAX_HEIGHT);
            let (_, short) = shot("poucas", Access::Allowed, &items[2..4], 240.0, &[], None);
            assert!(short < 240.0);
            let (_, empty) = shot("vazio", Access::Allowed, &[], 118.0, &[], None);
            assert_eq!(empty, 118.0);
            let (_, denied) = shot("sem-acesso", Access::Denied, &[], 150.0, &[], None);
            assert!(denied > 100.0 && denied <= 160.0);

            let wheel = Input { cursor: Some((100.0, 200.0)), wheel: -30.0, ..Default::default() };
            let (rolled, _) = shot("rolado", Access::Allowed, &items, MAX_HEIGHT, &[wheel], None);
            assert!(rolled.panel.scroll > 0.0);

            let click = |x: f32, y: f32| Input {
                cursor: Some((x, y)),
                press: Some((x, y)),
                released: true,
                ..Default::default()
            };
            // "Limpar tudo", o x do primeiro cartão e o próprio cartão.
            let dismiss = click(WIDTH - MARGIN - 16.0, HEADER + 16.0);
            let events = [click(290.0, 22.0), dismiss, click(150.0, HEADER + 30.0)];
            let (clicked, _) = shot("cliques", Access::Allowed, &items, MAX_HEIGHT, &events, None);
            assert_eq!(clicked.actions, [Action::Clear, Action::Dismiss(0), Action::Open(0)]);
        }
    }
}
