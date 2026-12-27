//! Aviso (toast) do próprio Windows: fica invisível enquanto a ilha mostra a notificação, e é ele
//! quem recebe o clique dado nela. Só o aviso sabe que tela o programa deve abrir.

use super::{
    notifications::{self, Access, Notification},
    shared::Shared,
    shell, windows as apps,
};
use std::{
    cell::RefCell,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{COLORREF, CloseHandle, HWND, LPARAM, RECT, WPARAM},
    System::{Com::*, Threading::*},
    UI::{Accessibility::*, WindowsAndMessaging::*},
};
use windows::core::{BSTR, Error, PWSTR, Result, w};

/// Estilos que escondem a janela e deixam os cliques passarem. O Windows não usa os dois juntos
/// nestas janelas: a presença deles indica que fomos nós.
const HIDDEN: isize = (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as isize;
/// O aviso desliza ao aparecer e só no fim mostra os botões.
const SETTLE: u32 = 60;
/// O aviso não informa o que muda dentro dele: durante a digitação, é relido neste intervalo, em
/// milissegundos.
const TYPING: u32 = 50;
/// Tempo para a notificação chegar também à ilha; sem ela lá, quem mostra os botões é o Windows.
const ARRIVAL: Duration = Duration::from_millis(1500);
/// Botões que cabem na ilha.
const MAX_BUTTONS: usize = 3;
/// Idade em que um aviso ainda pode estar por aparecer, e quanto esperar por ele, em milissegundos.
const FRESH: Duration = Duration::from_secs(8);
const PATIENCE: u64 = 2500;
const MSG_REFRESH: u32 = WM_APP + 1;

// Nomes internos das peças do aviso; não mudam com o idioma.
const BANNER: &str = "ToastCenterScrollViewer";
const BUTTON: &str = "VerbButton";
const FIELD: &str = "Edit";
const SEND: &str = "BuddyButton";
const PICKER: &str = "Picker";
const CLOSE: &str = "DismissButton";

static WANTED: AtomicBool = AtomicBool::new(false);
static THREAD: AtomicU32 = AtomicU32::new(0);
static STATE: Shared<State> = Shared::new(State { toasts: Vec::new(), visible: false });

/// Os avisos que estão na tela do Windows, visíveis ou não.
#[derive(Clone, PartialEq, Default)]
pub struct State {
    pub toasts: Vec<Toast>,
    /// O próprio Windows os está mostrando, porque a ilha não consegue.
    pub visible: bool,
}

#[derive(Clone, PartialEq, Default)]
pub struct Toast {
    pub title: String,
    pub body: String,
    pub buttons: Vec<String>,
    pub field: Option<Field>,
}

/// Campo de resposta. Quem recebe o teclado é o do Windows; a ilha mostra o que foi escrito.
#[derive(Clone, PartialEq, Default)]
pub struct Field {
    pub hint: String,
    pub text: String,
    pub focused: bool,
    /// Se há um botão de enviar ao lado e se ele está ativo.
    pub send: Option<bool>,
}

/// O que pode ser clicado em um aviso, além dele mesmo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    Button(usize),
    Field,
    Send,
    Close,
}

impl State {
    pub fn find(&self, item: &Notification) -> Option<&Toast> {
        let wanted = (item.title.as_str(), item.body.as_str());
        self.toasts.iter().find(|toast| similarity((&toast.title, &toast.body), wanted) >= 2)
    }
}

impl Toast {
    pub fn has_actions(&self) -> bool {
        !self.buttons.is_empty() || self.field.is_some()
    }
}

pub fn state() -> State {
    STATE.get()
}

pub fn start() {
    std::thread::spawn(|| {
        if let Err(error) = watch() {
            eprintln!("avisos do Windows não acompanhados: {error}");
        }
    });
}

/// Esconde os avisos do Windows, porque a ilha está à vista, ou volta a mostrá-los.
pub fn set_hidden(hidden: bool) {
    if WANTED.swap(hidden, Ordering::Relaxed) != hidden {
        refresh();
    }
}

/// O que decide se os avisos ficam escondidos mudou.
pub fn refresh() {
    let thread = THREAD.load(Ordering::Relaxed);
    if thread != 0 {
        let _ = unsafe { PostThreadMessageW(thread, MSG_REFRESH, WPARAM(0), LPARAM(0)) };
    }
}

/// Devolve as janelas do Windows ao normal. Também é chamada pelo guardião.
pub fn restore() {
    WANTED.store(false, Ordering::Relaxed);
    for window in shell_windows() {
        reveal(window);
    }
}

// --- Janelas do Windows ---

/// Janelas do programa que mostra os avisos.
fn shell_windows() -> Vec<HWND> {
    let (mut found, mut last) = (Vec::new(), None);
    while let Ok(window) = unsafe { FindWindowExW(None, last, w!("Windows.UI.Core.CoreWindow"), None) } {
        if window.is_invalid() {
            break;
        }
        if is_shell(window) {
            found.push(window);
        }
        last = Some(window);
    }
    found
}

fn is_shell(window: HWND) -> bool {
    let (mut process, mut path) = (0, [0u16; 512]);
    let mut len = path.len() as u32;
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut process));
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) else { return false };
        let read = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len);
        let _ = CloseHandle(handle);
        read.is_ok() && String::from_utf16_lossy(&path[..len as usize]).ends_with("\\ShellExperienceHost.exe")
    }
}

fn hide(window: HWND) {
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
        if style & HIDDEN != HIDDEN {
            SetWindowLongPtrW(window, GWL_EXSTYLE, style | HIDDEN);
            let _ = SetLayeredWindowAttributes(window, COLORREF(0), 0, LWA_ALPHA);
        }
    }
}

fn reveal(window: HWND) {
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
        if style & HIDDEN == HIDDEN {
            let _ = SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongPtrW(window, GWL_EXSTYLE, style & !HIDDEN);
        }
    }
}

/// Parada, a janela dos avisos existe com altura zero. Serve para escondê-la antes do primeiro.
fn looks_like_banner(window: HWND) -> bool {
    let mut rect = RECT::default();
    let _ = unsafe { GetWindowRect(window, &mut rect) };
    rect.right - rect.left > 1 && rect.bottom == rect.top
}

// --- Leitura do conteúdo ---

struct Reader(IUIAutomation);

/// Uma notificação na tela do Windows.
struct Entry {
    element: IUIAutomationElement,
    title: String,
    body: String,
}

impl Reader {
    fn new() -> Result<Self> {
        Ok(Self(unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL) }?))
    }

    /// O elemento de nome interno `id` dentro da janela.
    fn part(&self, window: HWND, id: &str) -> Option<IUIAutomationElement> {
        self.find(&unsafe { self.0.ElementFromHandle(window) }.ok()?, id)
    }

    fn find(&self, inside: &IUIAutomationElement, id: &str) -> Option<IUIAutomationElement> {
        unsafe {
            let named =
                self.0.CreatePropertyCondition(UIA_AutomationIdPropertyId, &BSTR::from(id).into()).ok()?;
            inside.FindFirst(TreeScope_Descendants, &named).ok()
        }
    }

    fn text(&self, inside: &IUIAutomationElement, id: &str) -> String {
        self.find(inside, id).as_ref().map(name).unwrap_or_default()
    }

    /// Os avisos na janela.
    fn banners(&self, window: HWND) -> Vec<Entry> {
        let elements = || unsafe {
            let list = self.part(window, BANNER).ok_or_else(Error::empty)?;
            let kind = UIA_WindowControlTypeId.0.into();
            let kind = self.0.CreatePropertyCondition(UIA_ControlTypePropertyId, &kind)?;
            let all = list.FindAll(TreeScope_Descendants, &kind)?;
            (0..all.Length()?).map(|index| all.GetElement(index)).collect::<Result<Vec<_>>>()
        };
        let read = |element| Entry {
            title: self.text(&element, "TitleText"),
            body: self.text(&element, "MessageText"),
            element,
        };
        elements().unwrap_or_default().into_iter().map(read).collect()
    }

    fn all(&self, inside: &IUIAutomationElement, id: &str) -> Vec<IUIAutomationElement> {
        let elements = || unsafe {
            let named = self.0.CreatePropertyCondition(UIA_AutomationIdPropertyId, &BSTR::from(id).into())?;
            let all = inside.FindAll(TreeScope_Descendants, &named)?;
            (0..all.Length()?).map(|index| all.GetElement(index)).collect::<Result<Vec<_>>>()
        };
        elements().unwrap_or_default()
    }

    /// Lê o aviso inteiro e informa se a ilha consegue mostrá-lo.
    fn read(&self, entry: Entry) -> (Toast, bool) {
        let buttons: Vec<String> = self.all(&entry.element, BUTTON).iter().map(name).collect();
        let fields = self.all(&entry.element, FIELD);
        let field = fields.first().map(|field| unsafe {
            let value = field.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId);
            let text = value.and_then(|value| value.CurrentValue()).unwrap_or_default();
            let send = self.find(&entry.element, SEND);
            Field {
                hint: name(field),
                text: String::from_utf16_lossy(&text),
                focused: field.CurrentHasKeyboardFocus().is_ok_and(|focused| focused.as_bool()),
                send: send.map(|send| send.CurrentIsEnabled().is_ok_and(|enabled| enabled.as_bool())),
            }
        });
        let fits = buttons.len() <= MAX_BUTTONS
            && buttons.iter().all(|button| !button.is_empty())
            && fields.len() <= 1
            && self.find(&entry.element, PICKER).is_none();
        (Toast { title: entry.title, body: entry.body, buttons, field }, fits)
    }
}

fn name(element: &IUIAutomationElement) -> String {
    String::from_utf16_lossy(&unsafe { element.CurrentName() }.unwrap_or_default())
}

fn invoke(element: &IUIAutomationElement) -> bool {
    unsafe {
        let pattern = element.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId);
        pattern.and_then(|pattern| pattern.Invoke()).is_ok()
    }
}

/// 3: igual. 2: um texto continua o outro, que foi cortado. 1: só o título, porque falta um dos textos. 0: outra notificação.
fn similarity(entry: (&str, &str), wanted: (&str, &str)) -> u8 {
    let plain = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    if plain(entry.0) != plain(wanted.0) {
        return 0;
    }
    let (entry, wanted) = (plain(entry.1), plain(wanted.1));
    match () {
        _ if entry == wanted => 3,
        _ if entry.is_empty() || wanted.is_empty() => 1,
        _ if entry.starts_with(&wanted) || wanted.starts_with(&entry) => 2,
        _ => 0,
    }
}

/// A que corresponde a `wanted`. Só com o título igual, vale se não houver dúvida.
fn choose(scores: &[u8]) -> Option<usize> {
    let best = *scores.iter().max()?;
    let index = scores.iter().position(|&score| score == best)?;
    let alone = scores.iter().filter(|&&score| score > 0).count() == 1;
    (best >= 2 || best == 1 && alone).then_some(index)
}

fn pick(entries: Vec<Entry>, wanted: &Notification) -> Option<Entry> {
    let wanted = (wanted.title.as_str(), wanted.body.as_str());
    let scores: Vec<u8> =
        entries.iter().map(|entry| similarity((&entry.title, &entry.body), wanted)).collect();
    entries.into_iter().nth(choose(&scores)?)
}

// --- Acompanhamento ---

struct Watcher {
    reader: Reader,
    banner: Option<HWND>,
    /// Movimento da janela dos avisos: programa observado e o aviso pedido ao Windows.
    moves: Option<(u32, HWINEVENTHOOK)>,
    timer: usize,
    /// Desde quando há botões na tela sem a notificação correspondente na ilha.
    missing: Option<Instant>,
}

thread_local! {
    static WATCHER: RefCell<Option<Watcher>> = const { RefCell::new(None) };
}

fn watch() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let mut message = MSG::default();
        // Cria a fila de mensagens antes de divulgar a thread.
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);

        let mut watcher =
            Watcher { reader: Reader::new()?, banner: None, moves: None, timer: 0, missing: None };
        if let Some(window) = shell_windows().into_iter().find(|&window| looks_like_banner(window)) {
            watcher.follow(window);
        }
        watcher.apply();
        WATCHER.set(Some(watcher));
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        SetWinEventHook(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, None, Some(on_event), 0, 0, flags);
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            match message.message {
                MSG_REFRESH => with_watcher(Watcher::apply),
                WM_TIMER => with_watcher(Watcher::settled),
                _ => _ = DispatchMessageW(&message),
            }
        }
    }
    Ok(())
}

fn with_watcher(action: impl FnOnce(&mut Watcher)) {
    // Consultar outro programa pode entregar um aviso no meio da consulta; o próximo o cobre.
    WATCHER.with(|watcher| {
        if let Ok(mut watcher) = watcher.try_borrow_mut()
            && let Some(watcher) = watcher.as_mut()
        {
            action(watcher);
        }
    });
}

unsafe extern "system" fn on_event(
    _: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if object == OBJID_WINDOW.0 && child == 0 {
        with_watcher(|watcher| watcher.event(event, window));
    }
}

impl Watcher {
    fn event(&mut self, event: u32, window: HWND) {
        let known = self.banner == Some(window);
        match event {
            EVENT_OBJECT_UNCLOAKED if !known && !is_shell(window) => return,
            EVENT_OBJECT_UNCLOAKED if self.reader.part(window, BANNER).is_some() => self.follow(window),
            // Não era a dos avisos.
            EVENT_OBJECT_UNCLOAKED if known => {
                reveal(window);
                self.banner = None;
                return;
            }
            EVENT_OBJECT_CLOAKED | EVENT_OBJECT_LOCATIONCHANGE if known => {}
            _ => return,
        }
        // Já pode ter saído com botões da vez anterior.
        if event != EVENT_OBJECT_LOCATIONCHANGE {
            self.apply();
        }
        self.reread_in(SETTLE);
    }

    fn reread_in(&mut self, milliseconds: u32) {
        self.timer = unsafe { SetTimer(None, self.timer, milliseconds, None) };
    }

    fn follow(&mut self, window: HWND) {
        self.banner = Some(window);
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
        if self.moves.is_some_and(|(watched, _)| watched == process) {
            return;
        }
        unsafe {
            if let Some((_, hook)) = self.moves.take() {
                let _ = UnhookWinEvent(hook);
            }
            let event = EVENT_OBJECT_LOCATIONCHANGE;
            let hook = SetWinEventHook(event, event, None, Some(on_event), process, 0, WINEVENT_OUTOFCONTEXT);
            self.moves = Some((process, hook));
        }
    }

    /// Lê os avisos na tela e esconde ou mostra a janela deles.
    fn apply(&mut self) {
        let Some(window) = self.banner else { return };
        let island = WANTED.load(Ordering::Relaxed) && notifications::state().access == Access::Allowed;
        let entries = if apps::is_cloaked(window) { Vec::new() } else { self.reader.banners(window) };
        let (toasts, fits): (Vec<Toast>, Vec<bool>) =
            entries.into_iter().map(|entry| self.reader.read(entry)).unzip();
        let actions = toasts.iter().any(Toast::has_actions);
        let typing = toasts.iter().filter_map(|toast| toast.field.as_ref()).any(|field| field.focused);
        let mut state = State { toasts, visible: false };
        let hidden = island && fits.iter().all(|&fits| fits) && !(actions && self.is_missing(&state));
        if hidden {
            hide(window)
        } else {
            reveal(window)
        }
        state.visible = !hidden;
        STATE.set(state);
        if !actions {
            self.missing = None;
        }
        if typing {
            self.reread_in(TYPING);
        } else if hidden && self.missing.is_some() {
            self.reread_in(ARRIVAL.as_millis() as u32 + 1);
        }
    }

    /// Se há botões que a ilha já deveria ter recebido e não recebeu.
    fn is_missing(&mut self, state: &State) -> bool {
        let known = notifications::state().items;
        let found = known.iter().filter(|item| state.find(item).is_some_and(Toast::has_actions)).count();
        if found > 0 {
            self.missing = None;
            return false;
        }
        self.missing.get_or_insert_with(Instant::now).elapsed() > ARRIVAL
    }

    fn settled(&mut self) {
        let _ = unsafe { KillTimer(None, self.timer) };
        self.timer = 0;
        self.apply();
    }
}

// --- Abrir ---

/// Faz o mesmo que clicar no aviso do Windows. Volta na hora.
///
/// Depois que o aviso vence, a maioria dos programas não recebe mais o clique, nem o dado na Central
/// de Ações: resta abrir o programa.
pub fn open(item: &Notification) {
    // Quem abre a janela é o programa da notificação: sem isto ela ficaria atrás das outras.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    let item = item.clone();
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // Um aviso recente pode ainda estar na fila do Windows, atrás de outro.
        let recent = item.time.elapsed().is_ok_and(|age| age < FRESH);
        if Reader::new().is_ok_and(|reader| click_within(&reader, &item, if recent { PATIENCE } else { 0 })) {
            return;
        }
        notifications::dismiss(item.id);
        if !item.aumid.is_empty() {
            shell::launch(&format!("shell:AppsFolder\\{}", item.aumid));
        }
    });
}

/// Tenta clicar por até `limit` milissegundos.
fn click_within(reader: &Reader, item: &Notification, limit: u64) -> bool {
    let started = Instant::now();
    loop {
        if click(reader, item) {
            return true;
        }
        if started.elapsed() >= Duration::from_millis(limit) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Clica no aviso, se ele ainda estiver na tela, mesmo invisível.
fn click(reader: &Reader, item: &Notification) -> bool {
    on_screen(reader, item).is_some_and(|entry| invoke(&entry.element))
}

fn on_screen(reader: &Reader, item: &Notification) -> Option<Entry> {
    shell_windows()
        .into_iter()
        .filter(|&window| !apps::is_cloaked(window))
        .find_map(|window| pick(reader.banners(window), item))
}

/// Faz o mesmo que clicar em uma parte do aviso do Windows. Volta na hora.
pub fn press(item: &Notification, part: Part) {
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    let item = item.clone();
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if !Reader::new().is_ok_and(|reader| press_part(&reader, &item, part)) {
            eprintln!("o aviso saiu da tela antes do clique em {part:?}");
        }
        refresh();
    });
}

fn press_part(reader: &Reader, item: &Notification, part: Part) -> bool {
    let Some(Entry { element, .. }) = on_screen(reader, item) else { return false };
    let named = |id| reader.find(&element, id);
    match part {
        Part::Button(index) => reader.all(&element, BUTTON).get(index).is_some_and(invoke),
        Part::Send => named(SEND).is_some_and(|send| invoke(&send)),
        Part::Close => named(CLOSE).is_some_and(|close| invoke(&close)),
        // Com o teclado nele, o aviso também não vence durante a digitação.
        Part::Field => named(FIELD).is_some_and(|field| unsafe { field.SetFocus() }.is_ok()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use windows::{
        Data::Xml::Dom::XmlDocument,
        Foundation::{IPropertyValue, TypedEventHandler},
        UI::Notifications::{
            ToastActivatedEventArgs, ToastNotification, ToastNotificationManager, ToastNotifier,
        },
        core::{HSTRING, IInspectable, Interface, h},
    };

    #[test]
    fn cut_text_is_the_same_notification() {
        let wanted = ("Ana", "Oi!\nPodemos marcar?");
        assert_eq!(similarity(("Ana", "Oi! Podemos marcar?"), wanted), 3);
        assert_eq!(similarity(("Ana", "Oi!"), wanted), 2);
        // Outra mensagem da mesma pessoa: abrir a tela dela seria um engano.
        assert_eq!(similarity(("Ana", "Tchau"), wanted), 0);
        assert_eq!(similarity(("Ana", ""), wanted), 1);
        assert_eq!(similarity(("Bia", "Oi! Podemos marcar?"), wanted), 0);
    }

    #[test]
    fn title_alone_only_without_doubt() {
        assert_eq!(choose(&[]), None);
        assert_eq!(choose(&[0, 0]), None);
        assert_eq!(choose(&[0, 1]), Some(1));
        assert_eq!(choose(&[1, 1]), None);
        assert_eq!(choose(&[1, 2, 3, 3]), Some(2));
    }

    /// Mostra uma notificação de teste em nome do PowerShell e anota qual delas foi aberta.
    fn send(name: &'static str, actions: &str) -> (ToastNotifier, ToastNotification) {
        let xml = XmlDocument::new().unwrap();
        let text = format!(
            "<toast launch='{name}'><visual><binding template='ToastGeneric'><text>macos-gui-teste</text>\
             <text>{name}</text><text>segunda linha</text></binding></visual>{actions}<audio silent='true'/></toast>"
        );
        xml.LoadXml(&HSTRING::from(text)).unwrap();
        let toast = ToastNotification::CreateToastNotification(&xml).unwrap();
        let opened = TypedEventHandler::new(|_, args: windows::core::Ref<'_, IInspectable>| {
            let args: ToastActivatedEventArgs = args.ok()?.cast()?;
            let mut opened = args.Arguments()?.to_string_lossy();
            for input in args.UserInput()? {
                let text: IPropertyValue = input.Value()?.cast()?;
                opened += &format!(" {}", text.GetString()?.to_string_lossy());
            }
            OPENED.lock().unwrap().push(opened);
            Ok(())
        });
        toast.Activated(&opened).unwrap();
        let app = h!("{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe");
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(app).unwrap();
        notifier.Show(&toast).unwrap();
        (notifier, toast)
    }

    static OPENED: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn pause(milliseconds: u64) {
        std::thread::sleep(Duration::from_millis(milliseconds));
    }

    fn item(name: &str) -> Notification {
        Notification {
            id: 0,
            app: String::new(),
            aumid: String::new(),
            title: "macos-gui-teste".into(),
            body: format!("{name}\nsegunda linha"),
            time: std::time::SystemTime::now(),
            icon_key: String::new(),
            icon: None,
        }
    }

    /// Com a dock aberta: manda notificações de teste e abre uma como um clique abriria.
    /// `cargo test -- --ignored --nocapture real_toasts`
    #[test]
    #[ignore]
    fn real_toasts() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let reader = Reader::new().unwrap();
        // Maior tempo que o aviso ficou à vista, e se está à vista agora.
        let watch = |time: u64| {
            let (started, mut seen, mut now) = (Instant::now(), 0, false);
            while started.elapsed() < Duration::from_millis(time) {
                let open = |&window: &HWND| !apps::is_cloaked(window) && !looks_like_banner(window);
                let style = |window| unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
                now = shell_windows().into_iter().filter(open).any(|window| style(window) & HIDDEN != HIDDEN);
                seen += u32::from(now);
                pause(5);
            }
            (seen, now)
        };
        let _first = send("um", "");
        println!("aviso comum (leituras à vista, no fim): {:?}", watch(900));
        assert!(click_within(&reader, &item("um"), 5000));
        pause(900);
        let _buttons = send("botões", "<actions><action content='Ok' arguments='ok'/></actions>");
        println!("com botões: {:?}", watch(1200));
        let ok = item("botões");
        assert!(press_part(&reader, &ok, Part::Button(0)));
        pause(1200);
        let list = "<input id='h' type='selection'><selection id='5' content='5 min'/></input>";
        let list =
            send("lista", &format!("<actions>{list}<action content='Adiar' arguments='a'/></actions>"));
        println!("com lista, que a ilha não mostra: {:?}", watch(1200));
        let _ = list.0.Hide(&list.1);
        pause(1200);
        let _last = send("dois", "");
        println!("comum depois da lista: {:?}", watch(900));
        assert!(click_within(&reader, &item("dois"), 5000));
        pause(500);
        assert!(!click(&reader, &item("três")));
        assert_eq!(*OPENED.lock().unwrap(), ["um", "ok", "dois"]);
    }

    /// Como `real_toasts`, mas quem clica é o mouse, na ilha: rode com um clique a caminho. Confere
    /// também se o programa da notificação consegue vir para a frente. A variável `ACOES` acrescenta
    /// botões e campos, no formato do Windows.
    #[test]
    #[ignore]
    fn real_click() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let _sent = send("clique", &std::env::var("ACOES").unwrap_or_default());
        let started = Instant::now();
        while OPENED.lock().unwrap().is_empty() && started.elapsed() < Duration::from_secs(10) {
            pause(10);
        }
        println!("aberta {:?} em {:?}", OPENED.lock().unwrap(), started.elapsed());
        unsafe {
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("Static"),
                w!("teste"),
                WS_POPUP | WS_VISIBLE,
                900,
                600,
                200,
                80,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            println!(
                "veio para a frente: {}",
                SetForegroundWindow(window).as_bool() && GetForegroundWindow() == window
            );
            pause(200);
            let _ = DestroyWindow(window);
        }
    }
}
