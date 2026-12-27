use super::*;
use crate::{
    platform::shell::IconPixels,
    ui::{Input, snapshot},
};
use std::{sync::Arc, time::SystemTime};

fn picture(size: u32) -> IconPixels {
    let pixel = |i: u32| [200, (i % size * 255 / size) as u8, (i / size * 255 / size) as u8, 255];
    IconPixels { width: size, height: size, data: (0..size * size).flat_map(pixel).collect() }
}

fn track(playing: bool) -> Option<media::Track> {
    Some(media::Track {
        title: "Título da música".into(),
        artist: "Artista".into(),
        playing,
        art_key: "teste-ilha-capa".into(),
        art: Some(Arc::new(picture(64))),
    })
}

fn notice(id: u32) -> Notification {
    Notification {
        id,
        app: "Mensagens".into(),
        aumid: String::new(),
        title: "Ana".into(),
        body: "Oi! Podemos marcar para amanhã às 10h?\nTenho um texto bem mais comprido aqui".into(),
        time: SystemTime::now(),
        icon_key: "teste-ilha-aviso".into(),
        icon: Some(Arc::new(picture(32))),
    }
}

fn sound(volume: f32) -> Option<audio::State> {
    Some(audio::State { volume, muted: false, device: "Caixas".into() })
}

fn quiet() -> Data {
    let notifications = notifications::State { access: Access::Allowed, items: Vec::new() };
    Data {
        track: None,
        sound: sound(0.5),
        notifications,
        volume_open: false,
        notifications_open: false,
        toasts: toast::State::default(),
    }
}

/// A ilha com dados e hora escolhidos pelo teste.
struct Sample {
    island: Island,
    data: Data,
    now: Instant,
    hovered: bool,
    requests: Vec<Request>,
    /// Maior largura desenhada.
    widest: f32,
}

impl Sample {
    fn new() -> Self {
        let now = Instant::now();
        let mut sample = Self {
            island: Island::new(0, now),
            data: quiet(),
            now,
            hovered: false,
            requests: Vec::new(),
            widest: 0.0,
        };
        sample.after(0.0);
        sample
    }

    fn after(&mut self, seconds: f32) -> Show {
        self.now += Duration::from_secs_f32(seconds);
        self.island.update(&self.data, self.now, false);
        self.island.show = self.island.choose(&self.data, self.now, self.hovered);
        self.island.show
    }
}

impl View for Sample {
    /// Cada quadro avança 20 ms.
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.now += Duration::from_millis(20);
        self.island.update(&self.data, self.now, false);
        self.requests.extend(self.island.draw(ui, &self.data, self.now));
        let island = &self.island;
        self.widest = self.widest.max(island.width.value);
        // Nada do que foi desenhado pode ficar cortado.
        let reach = island.reach(false);
        assert!(reach.0 >= island.width.value && reach.1 >= island.height.value);
    }
}

fn at(x: f32, y: f32) -> Input {
    Input { cursor: Some((CANVAS.0 / 2.0 + x, y)), ..Default::default() }
}

fn click(x: f32, y: f32) -> Input {
    Input { press: at(x, y).cursor, released: true, ..at(x, y) }
}

#[test]
fn starts_as_an_empty_pill_and_ignores_what_was_already_there() {
    let mut sample = Sample::new();
    sample.data.track = track(false);
    assert_eq!(sample.after(0.1), Show::Idle);

    let mut data = quiet();
    data.notifications.items = vec![notice(7)];
    let mut island = Island::new(0, sample.now);
    island.update(&data, sample.now, false);
    assert!(island.alert.is_none());
}

#[test]
fn volume_shows_for_a_moment() {
    let mut sample = Sample::new();
    sample.data.sound = sound(0.6);
    assert_eq!(sample.after(0.1), Show::Volume);
    assert_eq!(sample.after(1.0), Show::Volume);
    sample.data.sound = sound(0.7);
    assert_eq!(sample.after(0.1), Show::Volume);
    assert_eq!(sample.after(1.2), Show::Volume);
    assert_eq!(sample.after(0.4), Show::Idle);
    // Outra saída, ou o painel de som aberto.
    sample.data.sound = Some(audio::State { device: "Fone".into(), ..sound(0.2).unwrap() });
    assert_eq!(sample.after(0.1), Show::Idle);
    (sample.data.sound, sample.data.volume_open) = (sound(0.2), true);
    assert_eq!(sample.after(0.1), Show::Idle);
    sample.data.sound = sound(0.9);
    assert_eq!(sample.after(0.1), Show::Idle);
}

#[test]
fn notification_shows_once_and_waits_for_the_mouse() {
    let mut sample = Sample::new();
    sample.data.notifications.items = vec![notice(2), notice(1)];
    assert_eq!(sample.after(0.1), Show::Alert { rows: 0 });
    assert_eq!(sample.island.alert.as_ref().unwrap().id, 2);
    sample.hovered = true;
    assert_eq!(sample.after(4.9), Show::Alert { rows: 0 });
    sample.hovered = false;
    assert_eq!(sample.after(1.0), Show::Alert { rows: 0 });
    assert_eq!(sample.after(0.6), Show::Idle);
    // Dispensada e devolvida pelo Windows: não é nova.
    let items = std::mem::take(&mut sample.data.notifications.items);
    sample.after(0.1);
    sample.data.notifications.items = items;
    assert_eq!(sample.after(0.1), Show::Idle);
}

/// O aviso do Windows para uma notificação de teste.
fn toast_for(item: &Notification, buttons: &[&str], field: Option<toast::Field>) -> Toast {
    let buttons = buttons.iter().map(|text| text.to_string()).collect();
    Toast { title: item.title.clone(), body: item.body.clone(), buttons, field }
}

fn titled(id: u32, title: &str) -> Notification {
    Notification { title: title.into(), ..notice(id) }
}

#[test]
fn what_the_windows_shows_is_not_repeated() {
    let mut sample = Sample::new();
    let item = notice(4);
    sample.data.toasts = toast::State { toasts: vec![toast_for(&item, &["Adiar"], None)], visible: true };
    sample.data.notifications.items = vec![item];
    assert_eq!(sample.after(0.1), Show::Idle);
    sample.data.notifications.items.insert(0, titled(5, "Bia"));
    assert_eq!(sample.after(0.1), Show::Alert { rows: 0 });
}

#[test]
fn buttons_stay_until_answered() {
    let mut sample = Sample::new();
    let call = titled(1, "Chamada");
    sample.data.notifications.items = vec![call.clone()];
    assert_eq!(sample.after(0.1), Show::Alert { rows: 0 });
    // Os botões chegam depois do texto e seguram a notificação.
    sample.data.toasts.toasts = vec![toast_for(&call, &["Atender", "Recusar"], None)];
    assert_eq!(sample.after(0.1), Show::Alert { rows: 1 });
    assert_eq!(sample.after(60.0), Show::Alert { rows: 1 });
    // Outra passa na frente por um momento e a chamada volta.
    sample.data.notifications.items.insert(0, titled(2, "Bia"));
    assert_eq!(sample.after(0.1), Show::Alert { rows: 0 });
    assert_eq!(sample.after(5.1), Show::Idle);
    assert_eq!(sample.after(0.1), Show::Alert { rows: 1 });
    // O painel aberto não esconde o que precisa de resposta.
    sample.data.notifications_open = true;
    assert_eq!(sample.after(0.1), Show::Alert { rows: 1 });
    // Atendida em outro lugar.
    sample.data.toasts.toasts.clear();
    assert_eq!(sample.after(0.1), Show::Idle);
}

#[test]
fn typing_is_not_interrupted() {
    let mut sample = Sample::new();
    let item = titled(1, "Ana");
    let field = toast::Field { focused: true, ..Default::default() };
    sample.data.toasts.toasts = vec![toast_for(&item, &["Curtir"], Some(field))];
    sample.data.notifications.items = vec![item];
    assert_eq!(sample.after(0.1), Show::Alert { rows: 2 });
    sample.data.notifications.items.insert(0, titled(2, "Bia"));
    assert_eq!(sample.after(0.1), Show::Alert { rows: 2 });
}

/// Grava `target/snapshots/ilha-botoes.png` e `ilha-resposta.png` e clica em cada parte.
#[test]
fn actions_can_be_clicked() {
    let folder = std::path::Path::new("target/snapshots");
    std::fs::create_dir_all(folder).unwrap();
    let press = |buttons: &[&str], field: Option<toast::Field>, name: &str, clicks: &[(f32, f32)]| {
        clicks
            .iter()
            .map(|&(x, y)| {
                let mut sample = Sample::new();
                let item = notice(1);
                sample.data.toasts.toasts = vec![toast_for(&item, buttons, field.clone())];
                sample.data.notifications.items = vec![item];
                let path = folder.join(format!("ilha-{name}.png"));
                snapshot(&mut sample, CANVAS, true, &[Input::default(); 40], &path);
                let clicked = folder.join("ilha-clique.png");
                snapshot(&mut sample, CANVAS, true, &[click(x, y)], &clicked);
                match sample.requests.pop() {
                    Some(Request::Press(_, part)) => Some(part),
                    Some(Request::Open(_)) => panic!("abriu o programa em vez de {x} {y}"),
                    _ => None,
                }
            })
            .collect::<Vec<_>>()
    };
    let row = TOP + ALERT + 10.0;
    let parts = press(
        &["Atender", "Recusar"],
        None,
        "botoes",
        &[(-80.0, row), (80.0, row), (156.0, 25.0), (0.0, row)],
    );
    assert_eq!(parts, [Some(Part::Button(0)), Some(Part::Button(1)), Some(Part::Close), None]);
    let field = toast::Field {
        hint: "Responder...".into(),
        text: "Pode ser às 10h, combinado! Levo os documentos e chego um pouco antes".into(),
        focused: true,
        send: Some(true),
    };
    let clicks = [(-80.0, row), (150.0, row), (0.0, row + ROW)];
    let parts = press(&["Curtir"], Some(field), "resposta", &clicks);
    assert_eq!(parts, [Some(Part::Field), Some(Part::Send), Some(Part::Button(0))]);
}

#[test]
fn paused_music_leaves_after_a_while() {
    let mut sample = Sample::new();
    sample.data.track = track(true);
    assert_eq!(sample.after(0.1), Show::Music);
    assert_eq!(sample.after(60.0), Show::Music);
    sample.data.track = track(false);
    assert_eq!(sample.after(0.1), Show::Music);
    assert_eq!(sample.after(7.0), Show::Music);
    assert_eq!(sample.after(1.5), Show::Idle);
    sample.data.track = track(true);
    assert_eq!(sample.after(0.1), Show::Music);
    sample.data.track = None;
    assert_eq!(sample.after(0.1), Show::Idle);
}

#[test]
fn what_happened_while_hidden_is_not_news() {
    let mut sample = Sample::new();
    sample.data.sound = sound(0.9);
    sample.data.notifications.items = vec![notice(3)];
    sample.now += Duration::from_secs(60);
    sample.island.update(&sample.data, sample.now, true);
    assert_eq!(sample.after(0.1), Show::Idle);
}

/// Grava `target/snapshots/ilha-*.png` e clica como o usuário clicaria.
#[test]
fn screens() {
    let folder = std::path::Path::new("target/snapshots");
    std::fs::create_dir_all(folder).unwrap();
    let shot = |sample: &mut Sample, name: &str, events: &[Input]| {
        // O último quadro não tem mouse.
        snapshot(sample, CANVAS, true, events, &folder.join(format!("ilha-{name}.png")));
        sample.island.show
    };
    let still = [Input::default(); 40];
    let over = [at(0.0, 10.0); 40];
    let mut sample = Sample::new();
    assert_eq!(shot(&mut sample, "vazia", &still), Show::Idle);
    // Sem música, clicar na pílula não faz nada.
    assert_eq!(shot(&mut sample, "vazia", &[click(0.0, 10.0)]), Show::Idle);
    sample.data.sound = sound(0.4);
    assert_eq!(shot(&mut sample, "volume", &still), Show::Volume);
    sample.now += Duration::from_secs(2);
    sample.data.track = track(true);
    assert_eq!(shot(&mut sample, "musica", &still), Show::Music);

    // Sob o mouse ela cresce um pouco.
    sample.widest = 0.0;
    assert_eq!(shot(&mut sample, "sob-o-mouse", &over), Show::Music);
    assert!(sample.widest >= Show::Music.size().0 + 10.0);

    let open = [&[click(0.0, 10.0)][..], &over].concat();
    assert_eq!(shot(&mut sample, "controles", &open), Show::Player);
    // Pausar não fecha os controles; clicar fora dos botões fecha.
    assert_eq!(shot(&mut sample, "controles", &[click(0.0, 88.0)]), Show::Player);
    assert!(matches!(sample.requests[..], [Request::Media(Action::TogglePlay)]));
    assert_eq!(shot(&mut sample, "abrindo", &[click(100.0, 30.0), at(0.0, 10.0)]), Show::Music);
    // Fecham sozinhos quando o mouse sai.
    assert_eq!(shot(&mut sample, "controles", &open), Show::Player);
    assert_eq!(shot(&mut sample, "musica", &[Input::default(); 60]), Show::Music);

    sample.requests.clear();
    sample.data.notifications.items = vec![notice(9)];
    assert_eq!(shot(&mut sample, "aviso", &still), Show::Alert { rows: 0 });
    assert_eq!(shot(&mut sample, "fechando", &[click(0.0, 30.0)]), Show::Music);
    assert!(matches!(&sample.requests[..], [Request::Open(item)] if item.id == 9));
}
