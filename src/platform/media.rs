//! Música ou vídeo tocando em qualquer app integrado ao Windows.

use super::{shared::Shared, shell::IconPixels};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::{
        Arc, OnceLock,
        mpsc::{Receiver, Sender, channel},
    },
};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::{Buffer, DataReader, IRandomAccessStreamReference, InputStreamOptions};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::Result;

#[derive(Clone, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// Identifica a capa, para guardar a imagem já carregada.
    pub art_key: String,
    pub art: Option<Arc<IconPixels>>,
}

static STATE: Shared<Option<Track>> = Shared::new(None);
static SERVICE: OnceLock<Sender<Message>> = OnceLock::new();

/// Maior lado da capa decodificada, em pixels.
const ART_SIZE: u32 = 160;
/// Capas maiores que isto são ignoradas.
const MAX_ART_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Command {
    TogglePlay,
    Next,
    Previous,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Message {
    Command(Command),
    Session,
    Properties,
    Playback,
}

pub fn start() {
    let (sender, receiver) = channel();
    if SERVICE.set(sender.clone()).is_err() {
        return;
    }
    std::thread::spawn(move || {
        if let Err(error) = run(sender, receiver) {
            eprintln!("controles de mídia indisponíveis: {error}");
        }
    });
}

pub fn state() -> Option<Track> {
    STATE.get()
}

pub fn toggle_play() {
    // Mostra o pedido na hora; o app confirma depois.
    if let Some(track) = STATE.get() {
        STATE.set(Some(Track { playing: !track.playing, ..track }));
    }
    send(Command::TogglePlay);
}

pub fn next() {
    send(Command::Next);
}

pub fn previous() {
    send(Command::Previous);
}

fn send(command: Command) {
    if let Some(service) = SERVICE.get() {
        let _ = service.send(Message::Command(command));
    }
}

/// O que resta fazer depois de juntar os avisos. Os comandos não são juntados: dois "próxima"
/// pulam duas músicas.
#[derive(Debug, Default, PartialEq)]
struct Batch {
    commands: Vec<Command>,
    session: bool,
    properties: bool,
    playback: bool,
}

fn merge(messages: impl Iterator<Item = Message>) -> Batch {
    let mut batch = Batch::default();
    for message in messages {
        match message {
            Message::Command(command) => batch.commands.push(command),
            Message::Session => batch.session = true,
            Message::Properties => batch.properties = true,
            Message::Playback => batch.playback = true,
        }
    }
    batch
}

/// A sessão atual, com os avisos registrados enquanto existir.
struct Current {
    session: Session,
    properties: Option<i64>,
    playback: Option<i64>,
}

impl Current {
    fn open(manager: &Manager, sender: &Sender<Message>) -> Option<Self> {
        let session = manager.GetCurrentSession().ok()?;
        let changed = sender.clone();
        let properties = session
            .MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = changed.send(Message::Properties);
                Ok(())
            }))
            .ok();
        let changed = sender.clone();
        let playback = session
            .PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                let _ = changed.send(Message::Playback);
                Ok(())
            }))
            .ok();
        Some(Self { session, properties, playback })
    }

    fn playing(&self) -> bool {
        let status = self.session.GetPlaybackInfo().and_then(|info| info.PlaybackStatus());
        status.is_ok_and(|status| status == Status::Playing)
    }

    /// `previous` evita decodificar outra vez a mesma capa.
    fn read(&self, previous: Option<&Track>) -> Track {
        let properties = self.session.TryGetMediaPropertiesAsync().and_then(|request| request.join()).ok();
        let properties = properties.as_ref();
        let text = |value: Option<Result<windows::core::HSTRING>>| {
            value.and_then(Result::ok).map(|text| text.to_string_lossy()).unwrap_or_default()
        };
        let bytes = properties.and_then(|p| p.Thumbnail().ok()).and_then(|art| read_bytes(&art).ok());
        let art_key = bytes.as_deref().map(art_key).unwrap_or_default();
        let art = match previous {
            Some(track) if track.art_key == art_key => track.art.clone(),
            _ => bytes.and_then(|bytes| crate::render::decode(&bytes, ART_SIZE)).map(Arc::new),
        };
        Track {
            title: text(properties.map(|p| p.Title())),
            artist: text(properties.map(|p| p.Artist())),
            playing: self.playing(),
            art_key,
            art,
        }
    }

    /// Informa se o app aceitou.
    fn run(&self, command: Command) -> bool {
        let request = match command {
            Command::TogglePlay => self.session.TryTogglePlayPauseAsync(),
            Command::Next => self.session.TrySkipNextAsync(),
            Command::Previous => self.session.TrySkipPreviousAsync(),
        };
        request.and_then(|request| request.join()).unwrap_or(false)
    }
}

impl Drop for Current {
    fn drop(&mut self) {
        if let Some(token) = self.properties {
            let _ = self.session.RemoveMediaPropertiesChanged(token);
        }
        if let Some(token) = self.playback {
            let _ = self.session.RemovePlaybackInfoChanged(token);
        }
    }
}

/// Muda junto com o conteúdo da capa.
fn art_key(bytes: &[u8]) -> String {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    format!("midia-{:016x}", hasher.finish())
}

fn read_bytes(art: &IRandomAccessStreamReference) -> Result<Vec<u8>> {
    let stream = art.OpenReadAsync()?.join()?;
    let size = stream.Size()?.min(MAX_ART_BYTES) as u32;
    let buffer = Buffer::Create(size)?;
    // O Windows pode devolver outro buffer no lugar do que recebeu.
    let buffer = stream.ReadAsync(&buffer, size, InputStreamOptions::None)?.join()?;
    let mut bytes = vec![0; buffer.Length()? as usize];
    DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

fn run(sender: Sender<Message>, receiver: Receiver<Message>) -> Result<()> {
    // Exigido pela decodificação da capa.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
    let manager = Manager::RequestAsync()?.join()?;
    let changed = sender.clone();
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = changed.send(Message::Session);
        Ok(())
    }))?;
    let mut current = Current::open(&manager, &sender);
    STATE.set(current.as_ref().map(|current| current.read(None)));
    while let Ok(first) = receiver.recv() {
        let mut batch = merge(std::iter::once(first).chain(receiver.try_iter()));
        for command in std::mem::take(&mut batch.commands) {
            // Se o app recusar, o que está na tela volta a ser o real.
            batch.playback |= !current.as_ref().is_some_and(|current| current.run(command));
        }
        if batch.session {
            drop(current.take());
            current = Current::open(&manager, &sender);
        }
        let shown = STATE.get();
        let track = current.as_ref().and_then(|current| {
            if batch.session || batch.properties {
                Some(current.read(shown.as_ref()))
            } else if batch.playback {
                shown.clone().map(|track| Track { playing: current.playing(), ..track })
            } else {
                shown.clone()
            }
        });
        STATE.set(track);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Storage::Streams::DataWriter;
    use windows::core::Interface;

    #[test]
    fn notices_are_joined_but_commands_are_not() {
        let messages = [
            Message::Command(Command::Next),
            Message::Properties,
            Message::Command(Command::Next),
            Message::Properties,
            Message::Playback,
        ];
        let expected = Batch {
            commands: vec![Command::Next, Command::Next],
            session: false,
            properties: true,
            playback: true,
        };
        assert_eq!(merge(messages.into_iter()), expected);
    }

    #[test]
    fn art_key_follows_the_content() {
        assert_eq!(art_key(b"capa"), art_key(b"capa"));
        assert_ne!(art_key(b"capa"), art_key(b"outra"));
    }

    #[test]
    fn art_is_read_from_a_stream_and_reduced() {
        use windows::Storage::Streams::{InMemoryRandomAccessStream, RandomAccessStreamReference};
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().unwrap();
        let file = std::env::temp_dir().join("macos-gui-capa-teste.png");
        crate::render::snapshot::Snapshot::new(320, 160).unwrap().save(&file).unwrap();
        let png = std::fs::read(&file).unwrap();
        std::fs::remove_file(&file).unwrap();

        let stream = InMemoryRandomAccessStream::new().unwrap();
        let writer = DataWriter::CreateDataWriter(&stream).unwrap();
        writer.WriteBytes(&png).unwrap();
        writer.StoreAsync().unwrap().join().unwrap();
        writer.DetachStream().unwrap();
        stream.Seek(0).unwrap();
        let art = RandomAccessStreamReference::CreateFromStream(&stream).unwrap();
        let bytes = read_bytes(&art.cast().unwrap()).unwrap();
        assert_eq!(bytes, png);
        let image = crate::render::decode(&bytes, ART_SIZE).unwrap();
        assert_eq!((image.width, image.height), (160, 80));
    }

    /// Só leitura. `cargo test -- --ignored --nocapture real_media`
    #[test]
    #[ignore]
    fn real_media() {
        start();
        std::thread::sleep(std::time::Duration::from_secs(3));
        match state() {
            Some(track) => println!(
                "tocando: {} | {} | {} | capa {:?}",
                track.title,
                track.artist,
                track.playing,
                track.art.map(|art| (art.width, art.height))
            ),
            None => println!("nenhuma sessão de mídia"),
        }
    }
}
