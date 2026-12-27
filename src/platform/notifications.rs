//! Notificações da Central de Ações do Windows.

use super::{
    shared::Shared,
    shell::{self, IconPixels},
    toast,
    tray::Burst,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::core::{HSTRING, Result, w};
use windows::{
    ApplicationModel::AppInfo,
    Foundation::{Size, TypedEventHandler},
    Storage::Streams::DataReader,
    UI::Notifications::{Management::*, *},
    Win32::{
        Foundation::{HANDLE, WAIT_OBJECT_0},
        Storage::FileSystem::*,
        System::{Com::*, Registry::*, Threading::*},
    },
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Access {
    /// Ainda não perguntado ou sem resposta.
    Unknown,
    Allowed,
    /// Negado pelo usuário ou não oferecido pelo Windows a este programa.
    Denied,
}

#[derive(Clone, PartialEq)]
pub struct Notification {
    pub id: u32,
    pub app: String,
    /// Identidade do programa; vazia se ele não se identifica.
    pub aumid: String,
    pub title: String,
    pub body: String,
    pub time: SystemTime,
    /// Identifica o ícone, para guardar a imagem já carregada.
    pub icon_key: String,
    pub icon: Option<Arc<IconPixels>>,
}

#[derive(Clone, PartialEq)]
pub struct State {
    pub access: Access,
    /// Da mais nova para a mais antiga.
    pub items: Vec<Notification>,
}

static STATE: Shared<State> = Shared::new(State { access: Access::Unknown, items: Vec::new() });

enum Command {
    Refresh,
    /// O Windows avisou que a lista mudou; costuma vir em rajadas.
    Changed,
    Remove(Vec<u32>),
}

/// Espera até a segunda leitura depois de um aviso.
const SETTLE: Duration = Duration::from_secs(3);

static COMMANDS: Mutex<Vec<Command>> = Mutex::new(Vec::new());
/// Evento que acorda a thread do serviço.
static WAKE: OnceLock<isize> = OnceLock::new();

pub fn start() {
    spawn();
    // O pedido de permissão sai da thread da interface; a resposta chega depois.
    let request = || -> Result<()> {
        let listener = UserNotificationListener::Current()?;
        if listener.GetAccessStatus()? == UserNotificationListenerAccessStatus::Unspecified {
            listener.RequestAccessAsync()?.when(|_| refresh())?;
        }
        Ok(())
    };
    if let Err(error) = request() {
        eprintln!("notificações sem acesso: {error}");
    }
}

/// Parte que só lê, separada do pedido de permissão para os testes.
fn spawn() {
    let Ok(wake) = (unsafe { CreateEventW(None, false, false, None) }) else { return };
    if WAKE.set(wake.0 as isize).is_ok() {
        std::thread::spawn(watch);
    }
}

pub fn state() -> State {
    STATE.get()
}

fn send(command: Command) {
    let Some(&wake) = WAKE.get() else { return };
    COMMANDS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(command);
    let _ = unsafe { SetEvent(HANDLE(wake as _)) };
}

/// Lê de novo, para o caso de o acesso ter mudado nas configurações.
pub fn refresh() {
    send(Command::Refresh);
}

pub fn dismiss(id: u32) {
    remove(vec![id]);
}

/// Remove as que estão na tela, e não outra que tenha acabado de chegar.
pub fn clear() {
    remove(STATE.get().items.iter().map(|item| item.id).collect());
}

fn remove(ids: Vec<u32>) {
    // Some da tela na hora; se o Windows recusar, volta na próxima leitura.
    let mut state = STATE.get();
    state.items.retain(|item| !ids.contains(&item.id));
    STATE.set(state);
    send(Command::Remove(ids));
}

/// Uma por uma: `ClearNotifications` não tem efeito para programas não empacotados.
fn remove_from_windows(listener: &UserNotificationListener, ids: &[u32]) {
    for &id in ids {
        if let Err(error) = listener.RemoveNotification(id) {
            eprintln!("notificação não removida: {error}");
        }
    }
}

/// Avisos usados quando o evento da API falha. O conteúdo é sempre lido pela API.
struct Watch {
    /// Chave em que o Windows anota a hora da última notificação de cada app.
    registry: Option<(HKEY, HANDLE)>,
    /// O banco fica aberto e a pasta raramente avisa; cobre as vezes em que ele é regravado.
    folder: Option<HANDLE>,
}

impl Watch {
    fn open() -> Self {
        let registry = || unsafe {
            let path = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings");
            let mut key = HKEY::default();
            RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_NOTIFY, &mut key).ok().ok()?;
            let watched = (key, CreateEventW(None, false, false, None).ok()?);
            arm(watched).then_some(watched)
        };
        let folder = || {
            let local = std::env::var("LOCALAPPDATA").ok()?;
            let folder = HSTRING::from(format!("{local}\\Microsoft\\Windows\\Notifications"));
            let filter =
                FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_FILE_NAME;
            unsafe { FindFirstChangeNotificationW(&folder, false, filter) }.ok()
        };
        Self { registry: registry(), folder: folder() }
    }

    fn handles(&self) -> impl Iterator<Item = HANDLE> {
        self.registry.map(|(_, event)| event).into_iter().chain(self.folder)
    }

    /// Cada aviso vale uma vez: pede o próximo.
    fn rearm(&self, signaled: HANDLE) {
        match self.registry {
            Some(watched) if watched.1 == signaled => _ = arm(watched),
            _ => _ = unsafe { FindNextChangeNotification(signaled) },
        }
    }
}

fn arm((key, event): (HKEY, HANDLE)) -> bool {
    let filter = REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET;
    unsafe { RegNotifyChangeKeyValue(key, true, filter, Some(event), true) }.is_ok()
}

/// O evento da API só funciona para apps empacotados em várias versões do Windows.
fn subscribe(listener: &UserNotificationListener) -> Result<i64> {
    listener.NotificationChanged(&TypedEventHandler::new(|_, _| {
        send(Command::Changed);
        Ok(())
    }))
}

fn watch() {
    let Some(&wake) = WAKE.get() else { return };
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let Ok(listener) = UserNotificationListener::Current() else {
        STATE.set(State { access: Access::Denied, items: Vec::new() });
        return;
    };
    let watched = match subscribe(&listener) {
        Ok(_) => Watch { registry: None, folder: None },
        Err(_) => Watch::open(),
    };
    let handles: Vec<HANDLE> = std::iter::once(HANDLE(wake as _)).chain(watched.handles()).collect();
    let mut logos = HashMap::new();
    let mut burst = Burst::default();
    let mut again: Option<Instant> = None;
    let mut publish = |listener| {
        if let Some(state) = read(listener, &mut logos) {
            let changed = STATE.get().access != state.access;
            STATE.set(state);
            if changed {
                toast::refresh();
            }
        }
    };
    publish(&listener);
    loop {
        let now = Instant::now();
        let wait = [burst.due_in(now), again.map(|at| at.saturating_duration_since(now))];
        let timeout = wait.into_iter().flatten().min().map_or(INFINITE, |wait| wait.as_millis() as u32 + 1);
        let signaled = unsafe { WaitForMultipleObjects(&handles, false, timeout) };
        let index = signaled.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
        // O primeiro é o evento dos comandos.
        if let Some(&handle) = handles.get(index).filter(|_| index > 0) {
            watched.rearm(handle);
            burst.note(Instant::now());
            // O aviso pode chegar antes de a notificação estar gravada: confere mais uma vez.
            again = Some(Instant::now() + SETTLE);
        }
        let commands = std::mem::take(&mut *COMMANDS.lock().unwrap_or_else(|p| p.into_inner()));
        let mut asked = false;
        for command in commands {
            match command {
                Command::Changed => {
                    burst.note(Instant::now());
                    continue;
                }
                Command::Refresh => {}
                Command::Remove(ids) => remove_from_windows(&listener, &ids),
            }
            asked = true;
        }
        let settled = again.is_some_and(|at| Instant::now() >= at);
        if settled {
            again = None;
        }
        if burst.take(Instant::now()) || settled || asked {
            publish(&listener);
        }
    }
}

// --- Leitura ---

/// `None` quando a consulta falha: o estado anterior continua valendo.
fn read(listener: &UserNotificationListener, logos: &mut Logos) -> Option<State> {
    let access = match listener.GetAccessStatus().ok()? {
        UserNotificationListenerAccessStatus::Allowed => Access::Allowed,
        UserNotificationListenerAccessStatus::Unspecified => Access::Unknown,
        _ => Access::Denied,
    };
    if access != Access::Allowed {
        return Some(State { access, items: Vec::new() });
    }
    let list = listener.GetNotificationsAsync(NotificationKinds::Toast).ok()?.join().ok()?;
    let mut items: Vec<_> = list.into_iter().filter_map(|item| parse(&item, logos).ok()).collect();
    items.sort_by(|a, b| b.time.cmp(&a.time).then(b.id.cmp(&a.id)));
    Some(State { access, items })
}

/// Ícones já carregados, por app.
type Logos = HashMap<String, Option<Arc<IconPixels>>>;

fn parse(item: &UserNotification, logos: &mut Logos) -> Result<Notification> {
    // Alguns programas antigos não se identificam; a notificação aparece mesmo assim.
    let info = item.AppInfo().ok();
    let aumid = info
        .as_ref()
        .and_then(|info| info.AppUserModelId().ok())
        .map(|id| id.to_string_lossy())
        .unwrap_or_default();
    let app = info
        .as_ref()
        .and_then(|info| info.DisplayInfo().ok()?.DisplayName().ok())
        .map(|name| name.to_string_lossy())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Aplicativo".into());
    let icon =
        logos.entry(aumid.clone()).or_insert_with(|| logo(info.as_ref()?, &aumid).map(Arc::new)).clone();

    let visual = item.Notification()?.Visual()?;
    let binding = visual
        .GetBinding(&KnownNotificationBindings::ToastGeneric()?)
        .or_else(|_| visual.Bindings()?.GetAt(0))?;
    let texts = binding.GetTextElements()?.into_iter().filter_map(|element| element.Text().ok());
    let (title, body) = split_text(texts.map(|text| text.to_string_lossy()));

    Ok(Notification {
        id: item.Id()?,
        app,
        title,
        body,
        time: system_time(item.CreationTime()?.universal_time),
        icon_key: format!("notif:{aumid}"),
        icon,
        aumid,
    })
}

/// O primeiro texto é o título; os demais formam o corpo.
fn split_text(texts: impl Iterator<Item = String>) -> (String, String) {
    let mut texts = texts.map(|text| text.trim().to_owned()).filter(|text| !text.is_empty());
    let title = texts.next().unwrap_or_default();
    (title, texts.collect::<Vec<_>>().join("\n"))
}

/// Converte um `DateTime` do WinRT: passos de 100 ns desde 1601.
fn system_time(ticks: i64) -> SystemTime {
    const UNIX: i64 = 116_444_736_000_000_000;
    let since = ticks.saturating_sub(UNIX).max(0) as u64;
    UNIX_EPOCH + Duration::from_nanos(since.saturating_mul(100))
}

fn logo(info: &AppInfo, aumid: &str) -> Option<IconPixels> {
    let packaged = || -> Result<Vec<u8>> {
        let size = Size { Width: 64.0, Height: 64.0 };
        let stream = info.DisplayInfo()?.GetLogo(size)?.OpenReadAsync()?.join()?;
        // Um logotipo maior que isto não é um ícone.
        let length = stream.Size()?.min(4 << 20) as u32;
        let reader = DataReader::CreateDataReader(&stream)?;
        reader.LoadAsync(length)?.join()?;
        let mut bytes = vec![0; reader.UnconsumedBufferLength()? as usize];
        reader.ReadBytes(&mut bytes)?;
        Ok(bytes)
    };
    packaged()
        .ok()
        .and_then(|bytes| crate::render::decode(&bytes, 64))
        // Programas comuns não entregam logotipo por aqui; o menu Iniciar tem o ícone deles.
        .or_else(|| shell::icon(&format!("shell:AppsFolder\\{aumid}"), 64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_text_is_the_title() {
        let texts = |list: &[&str]| split_text(list.iter().map(|text| text.to_string()));
        assert_eq!(texts(&[" Título ", "", "um", "dois"]), ("Título".into(), "um\ndois".into()));
        assert_eq!(texts(&[]), (String::new(), String::new()));
    }

    #[test]
    fn winrt_time_is_converted() {
        assert_eq!(system_time(116_444_736_000_000_000), UNIX_EPOCH);
        assert_eq!(system_time(116_444_736_010_000_000), UNIX_EPOCH + Duration::from_secs(1));
        assert_eq!(system_time(0), UNIX_EPOCH);
    }

    /// Só lê: nunca pede permissão nem remove nada. Imprime apenas contagens e tamanhos.
    /// `cargo test -- --ignored --nocapture real_notifications`
    #[test]
    #[ignore]
    fn real_notifications() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let listener = UserNotificationListener::Current().expect("serviço de notificações");
        let status = listener.GetAccessStatus().map(|status| status.0);
        println!("acesso (0 sem resposta, 1 permitido, 2 negado): {status:?}");
        match listener.GetNotificationsAsync(NotificationKinds::Toast).and_then(|request| request.join()) {
            Ok(list) => println!("consulta: {} notificações", list.into_iter().count()),
            Err(error) => println!("consulta falhou: {:#010x}", error.code().0),
        }
        match subscribe(&listener) {
            Ok(token) => {
                println!("evento NotificationChanged: aceito");
                let _ = listener.RemoveNotificationChanged(token);
            }
            Err(error) => println!("evento NotificationChanged: falhou {:#010x}", error.code().0),
        }

        // Quantos avisos chegam sozinhos e por causa da própria leitura.
        let watched = Watch::open();
        let handles: Vec<HANDLE> = watched.handles().collect();
        println!("vigias: registro {}, pasta {}", watched.registry.is_some(), watched.folder.is_some());
        let changes = |wait: u64| {
            let (end, mut count) = (Instant::now() + Duration::from_millis(wait), 0);
            while let Some(left) = end.checked_duration_since(Instant::now()) {
                let signaled = unsafe { WaitForMultipleObjects(&handles, false, left.as_millis() as u32) };
                let Some(&handle) = handles.get(signaled.0.wrapping_sub(WAIT_OBJECT_0.0) as usize) else {
                    break;
                };
                count += 1;
                watched.rearm(handle);
            }
            count
        };
        println!("avisos em 3 s sem ler: {}", changes(3000));
        let mut logos = HashMap::new();
        for round in 1..=3 {
            let started = Instant::now();
            let _ = read(&listener, &mut logos);
            println!("leitura {round}: {:?}, avisos depois: {}", started.elapsed(), changes(2000));
        }

        spawn();
        std::thread::sleep(Duration::from_secs(2));
        let state = state();
        println!("serviço: {:?}, {} itens", state.access, state.items.len());
        for (index, item) in state.items.iter().enumerate() {
            let size = item.icon.as_ref().map(|icon| (icon.width, icon.height));
            let lengths = (item.app.chars().count(), item.title.chars().count(), item.body.chars().count());
            println!("  {index}: letras (app, título, corpo) {lengths:?}, ícone {size:?}");
        }
    }

    /// Remove só as notificações de teste, com título "macos-gui-teste", e imprime contagens.
    #[test]
    #[ignore]
    fn real_removal() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let listener = UserNotificationListener::Current().unwrap();
        let count = || {
            let items = read(&listener, &mut HashMap::new()).unwrap().items;
            let mine: Vec<u32> =
                items.iter().filter(|item| item.title == "macos-gui-teste").map(|item| item.id).collect();
            (items.len() - mine.len(), mine)
        };
        let (others, mine) = count();
        println!("antes: {} de teste, {others} outras", mine.len());
        assert!(mine.len() > 1, "envie as notificações de teste antes");
        remove_from_windows(&listener, &mine);
        let (others, mine) = count();
        println!("depois: {} de teste, {others} outras", mine.len());
        assert!(mine.is_empty());
    }
}
