//! Ícones que os programas colocam na bandeja do Windows.
//!
//! No Windows 10 eles são botões de barras de ferramentas do Explorer, e cada botão aponta, na
//! memória dele, para os dados do dono: janela, número, mensagem de retorno e ícone. Aqui só se
//! lê: um buffer de dados é alocado no Explorer para as respostas, sem injetar código.

use super::{shared::Shared, shell::IconPixels};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{
        Arc, Mutex,
        atomic::{AtomicIsize, Ordering},
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{
        Diagnostics::Debug::ReadProcessMemory, LibraryLoader::GetModuleHandleW, Memory::*,
        ProcessStatus::K32GetMappedFileNameW, Threading::*,
    },
    UI::{Accessibility::*, Controls::*, Shell::NIN_SELECT, WindowsAndMessaging::*},
};
use windows::core::{PCWSTR, w};

#[derive(Clone, PartialEq)]
pub struct TrayIcon {
    /// Estável enquanto o ícone existir.
    pub id: u64,
    pub tooltip: String,
    /// Muda quando a imagem muda.
    pub image_key: String,
    pub image: Option<Arc<IconPixels>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Button {
    Left,
    Right,
}

/// O que é preciso para repassar um clique.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Owner {
    window: isize,
    uid: u32,
    message: u32,
    /// Protocolo pedido pelo programa: 0, 3 ou 4.
    version: u32,
}

impl Owner {
    fn hwnd(&self) -> HWND {
        HWND(self.window as _)
    }

    fn id(&self) -> u64 {
        (self.window as u32 as u64) << 32 | self.uid as u64
    }
}

static STATE: Shared<Vec<TrayIcon>> = Shared::new(Vec::new());
static OWNERS: Mutex<Vec<Owner>> = Mutex::new(Vec::new());
/// Janela da thread do serviço, para acordá-la.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
const MSG_REFRESH: u32 = WM_APP + 1;

pub fn start() {
    std::thread::spawn(watch);
}

pub fn state() -> Vec<TrayIcon> {
    STATE.get()
}

/// Lê de novo, a pedido do usuário: a barra de ferramentas do Explorer não avisa quando só a
/// imagem ou a dica de um ícone muda.
pub fn refresh() {
    let window = WINDOW.load(Ordering::Relaxed);
    if window != 0 {
        let _ = unsafe { PostMessageW(Some(HWND(window as _)), MSG_REFRESH, WPARAM(0), LPARAM(0)) };
    }
}

/// Repassa o clique ao programa dono do ícone.
pub fn click(id: u64, button: Button) {
    let owners = OWNERS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(owner) = owners.iter().find(|owner| owner.id() == id).copied() else { return };
    drop(owners);
    let mut process = 0;
    let mut cursor = POINT::default();
    unsafe {
        if owner.message == 0 || GetWindowThreadProcessId(owner.hwnd(), Some(&mut process)) == 0 {
            return;
        }
        // Sem isto o menu do programa abre atrás das janelas e não fecha ao clicar fora.
        let _ = AllowSetForegroundWindow(process);
        let _ = GetCursorPos(&mut cursor);
        for (wparam, lparam) in click_messages(owner, button, (cursor.x, cursor.y)) {
            let _ = SendNotifyMessageW(owner.hwnd(), owner.message, WPARAM(wparam), LPARAM(lparam));
        }
    }
}

/// Os pares (wParam, lParam) que o Explorer mandaria ao dono, na ordem.
fn click_messages(owner: Owner, button: Button, (x, y): (i32, i32)) -> Vec<(usize, isize)> {
    let (down, up, action) = match button {
        Button::Left => (WM_LBUTTONDOWN, WM_LBUTTONUP, NIN_SELECT),
        Button::Right => (WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU),
    };
    let word = |value: u32| value & 0xffff;
    let encode = |event: u32| {
        if owner.version == 4 {
            // Versão 4: coordenadas no wParam; evento e número do ícone no lParam.
            let point = word(x as u32) | word(y as u32) << 16;
            (point as usize, (word(event) | word(owner.uid) << 16) as isize)
        } else {
            (owner.uid as usize, event as isize)
        }
    };
    let mut messages = vec![encode(down), encode(up)];
    // Só a versão 0 não recebe o aviso de alto nível, que os programas antigos ignoram.
    if owner.version != 0 {
        messages.push(encode(action));
    }
    messages
}

// --- Leitura ---

/// Começo da estrutura do Explorer para a qual cada botão aponta.
const DATA_SIZE: usize = 32;
const TEXT_CAPACITY: usize = 4096;
const TIMEOUT: u32 = 500;
const MAX_BUTTONS: usize = 256;

/// Devolve o dono e o `HICON`, ou `None` se os bytes não têm a forma esperada.
fn parse_data(bytes: &[u8; DATA_SIZE]) -> Option<(Owner, isize)> {
    let long = |at: usize| u64::from_le_bytes(std::array::from_fn(|i| bytes[at + i]));
    let short = |at: usize| u32::from_le_bytes(std::array::from_fn(|i| bytes[at + i]));
    // Identificadores de janela e de ícone têm 32 bits, com ou sem sinal.
    let handle =
        |value: u64| (value >> 32 == 0 || value as i64 == value as i32 as i64).then_some(value as isize);
    let window = handle(long(0)).filter(|&window| window != 0)?;
    let message = short(12);
    if message > 0xffff {
        return None;
    }
    let version = match short(20) {
        version @ (0 | 3 | 4) => version,
        // Valor desconhecido: o protocolo com aviso de alto nível é o mais tolerante.
        _ => 3,
    };
    Some((Owner { window, uid: short(8), message, version }, handle(long(24))?))
}

/// `PROCESS_QUERY_INFORMATION` serve só para saber de qual arquivo um endereço veio.
const ACCESS: PROCESS_ACCESS_RIGHTS =
    PROCESS_ACCESS_RIGHTS(PROCESS_VM_OPERATION.0 | PROCESS_VM_READ.0 | PROCESS_QUERY_INFORMATION.0);

/// Buffer no processo do Explorer, onde ele escreve as respostas.
struct Remote {
    process: HANDLE,
    memory: *mut c_void,
    /// Uma resposta não chegou a tempo e ainda pode ser escrita no buffer.
    late: Cell<bool>,
    toolbar: HWND,
}

impl Remote {
    fn new(toolbar: HWND) -> Option<Self> {
        unsafe {
            let mut process = 0;
            GetWindowThreadProcessId(toolbar, Some(&mut process));
            let process = OpenProcess(ACCESS, false, process).ok()?;
            let size = size_of::<TBBUTTON>() + TEXT_CAPACITY * 2;
            let memory = VirtualAllocEx(process, None, size, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
            if memory.is_null() {
                let _ = CloseHandle(process);
                return None;
            }
            Some(Self { process, memory, late: Cell::new(false), toolbar })
        }
    }

    fn ask(&self, message: u32, wparam: usize, lparam: isize) -> Option<usize> {
        let mut answer = 0;
        let flags = SMTO_ABORTIFHUNG | SMTO_BLOCK;
        let sent = unsafe {
            SendMessageTimeoutW(
                self.toolbar,
                message,
                WPARAM(wparam),
                LPARAM(lparam),
                flags,
                TIMEOUT,
                Some(&mut answer),
            )
        };
        if sent.0 == 0 {
            self.late.set(true);
            return None;
        }
        Some(answer)
    }

    fn read<const N: usize>(&self, address: usize) -> Option<[u8; N]> {
        let mut bytes = [0u8; N];
        let mut read = 0;
        unsafe {
            let buffer = bytes.as_mut_ptr().cast();
            ReadProcessMemory(self.process, address as _, buffer, N, Some(&mut read)).ok()?;
        }
        (read == N).then_some(bytes)
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        // As mensagens são atendidas em ordem: se uma vazia volta, as atrasadas já terminaram.
        // Senão o buffer fica, pois liberá-lo faria o Explorer escrever em memória inválida.
        if self.late.replace(false) {
            self.ask(WM_NULL, 0, 0);
        }
        unsafe {
            if !self.late.get() {
                let _ = VirtualFreeEx(self.process, self.memory, 0, MEM_RELEASE);
            }
            let _ = CloseHandle(self.process);
        }
    }
}

struct Entry {
    owner: Owner,
    icon: isize,
    tooltip: String,
}

/// Botões visíveis de uma barra, na ordem em que aparecem.
fn read_toolbar(toolbar: HWND) -> Vec<Entry> {
    let Some(remote) = Remote::new(toolbar) else { return Vec::new() };
    let count = remote.ask(TB_BUTTONCOUNT, 0, 0).unwrap_or(0).min(MAX_BUTTONS);
    let mut buttons = Vec::new();
    for index in 0..count {
        match remote.ask(TB_GETBUTTON, index, remote.memory as isize) {
            Some(0) => continue,
            Some(_) => {}
            None => break,
        }
        let Some(raw) = remote.read::<{ size_of::<TBBUTTON>() }>(remote.memory as usize) else { break };
        let button: TBBUTTON = unsafe { std::ptr::read_unaligned(raw.as_ptr().cast()) };
        if button.fsState & TBSTATE_HIDDEN as u8 != 0 || button.dwData == 0 {
            continue;
        }
        let Some((owner, icon)) = remote.read(button.dwData).and_then(|bytes| parse_data(&bytes)) else {
            continue;
        };
        if !unsafe { IsWindow(Some(owner.hwnd())) }.as_bool() {
            continue;
        }
        if is_shown_elsewhere(&remote, owner.hwnd()) {
            continue;
        }
        let tooltip = button_text(&remote, button.idCommand as usize).unwrap_or_default();
        buttons.push(Entry { owner, icon, tooltip });
    }
    buttons
}

/// Rede e som do próprio Windows, que a barra já mostra com os ícones dela.
/// O nome da classe dessas janelas traz um endereço, que revela o componente que as criou.
fn is_shown_elsewhere(remote: &Remote, owner: HWND) -> bool {
    let mut name = [0u16; 64];
    let mut file = [0u16; 512];
    let (mut explorer, mut process) = (0, 0);
    let length = unsafe {
        GetWindowThreadProcessId(remote.toolbar, Some(&mut explorer));
        GetWindowThreadProcessId(owner, Some(&mut process));
        if process != explorer {
            return false;
        }
        let length = GetClassNameW(owner, &mut name) as usize;
        let Some(address) = class_address(&String::from_utf16_lossy(&name[..length])) else { return false };
        K32GetMappedFileNameW(remote.process, address as _, &mut file)
    };
    let file = String::from_utf16_lossy(&file[..length as usize]).to_lowercase();
    ["\\pnidui.dll", "\\sndvolsso.dll"].iter().any(|component| file.ends_with(component))
}

fn class_address(class: &str) -> Option<usize> {
    usize::from_str_radix(class.strip_prefix("ATL:")?, 16).ok()
}

fn button_text(remote: &Remote, command: usize) -> Option<String> {
    // Sem buffer, a resposta é só o tamanho; a mensagem não aceita limite.
    let length = remote.ask(TB_GETBUTTONTEXTW, command, 0)? as i32;
    if length <= 0 || length as usize >= TEXT_CAPACITY / 2 {
        return None;
    }
    let text = remote.memory as usize + size_of::<TBBUTTON>();
    let copied = remote.ask(TB_GETBUTTONTEXTW, command, text as isize)? as i32;
    let mut bytes = vec![0u8; usize::try_from(copied).ok()?.min(TEXT_CAPACITY / 2) * 2];
    unsafe {
        let buffer = bytes.as_mut_ptr().cast();
        ReadProcessMemory(remote.process, text as _, buffer, bytes.len(), None).ok()?;
    }
    let wide: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|&pair| u16::from_le_bytes(pair)).collect();
    Some(String::from_utf16_lossy(&wide).trim_end_matches('\0').to_owned())
}

fn child(parent: HWND, class: PCWSTR) -> Option<HWND> {
    unsafe { FindWindowExW(Some(parent), None, class, None) }.ok()
}

/// As barras de ícones: a dos ocultos e a dos visíveis, da esquerda para a direita na tela.
fn toolbars() -> Vec<HWND> {
    let top = |class| unsafe { FindWindowW(class, None) }.ok();
    let hidden = top(w!("NotifyIconOverflowWindow")).and_then(|window| child(window, w!("ToolbarWindow32")));
    let visible = top(w!("Shell_TrayWnd"))
        .and_then(|bar| child(bar, w!("TrayNotifyWnd")))
        .and_then(|area| child(area, w!("SysPager")))
        .and_then(|pager| child(pager, w!("ToolbarWindow32")));
    hidden.into_iter().chain(visible).collect()
}

fn read_icons() -> (Vec<TrayIcon>, Vec<Owner>) {
    let mut icons: Vec<TrayIcon> = Vec::new();
    let mut owners = Vec::new();
    for button in toolbars().into_iter().flat_map(read_toolbar) {
        let id = button.owner.id();
        if icons.iter().any(|icon| icon.id == id) {
            continue;
        }
        // Há programas que destroem o ícone logo depois de entregá-lo; fica a imagem anterior.
        let (image_key, image) = match icon_pixels(HICON(button.icon as _)) {
            Some(pixels) => (image_key(id, &pixels), Some(Arc::new(pixels))),
            None => state()
                .into_iter()
                .find(|icon| icon.id == id)
                .map_or_else(|| (format!("tray:{id:x}"), None), |icon| (icon.image_key, icon.image)),
        };
        icons.push(TrayIcon { id, tooltip: button.tooltip, image_key, image });
        owners.push(button.owner);
    }
    (icons, owners)
}

fn image_key(id: u64, pixels: &IconPixels) -> String {
    let mut hasher = DefaultHasher::new();
    (pixels.width, &pixels.data).hash(&mut hasher);
    format!("tray:{id:x}:{:x}", hasher.finish())
}

// --- Ícone ---

fn icon_pixels(icon: HICON) -> Option<IconPixels> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;
        let color = (!info.hbmColor.is_invalid()).then(|| bitmap_bits(info.hbmColor)).flatten();
        let mask = bitmap_bits(info.hbmMask);
        let monochrome = info.hbmColor.is_invalid();
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        let (width, height, mask) = mask?;
        if monochrome {
            compose(width, height / 2, None, &mask)
        } else {
            let (width, height, color) = color?;
            compose(width, height, Some(color), &mask)
        }
    }
}

/// Largura, altura e pixels BGRA de cima para baixo.
unsafe fn bitmap_bits(bitmap: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let mut info = BITMAP::default();
        GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&raw mut info as *mut c_void));
        let (width, height) = (info.bmWidth, info.bmHeight.abs());
        if !(1..=256).contains(&width) || !(1..=512).contains(&height) {
            return None;
        }
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut data = vec![0u8; (width * height * 4) as usize];
        let dc = GetDC(None);
        let buffer = data.as_mut_ptr() as *mut c_void;
        let lines = GetDIBits(dc, bitmap, 0, height as u32, Some(buffer), &mut header, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        (lines != 0).then_some((width as u32, height as u32, data))
    }
}

/// Junta cor e máscara em BGRA pré-multiplicado. Na máscara, branco é transparente.
/// Sem `color` o ícone é preto e branco, e a máscara traz uma segunda metade com o desenho.
fn compose(width: u32, height: u32, color: Option<Vec<u8>>, mask: &[u8]) -> Option<IconPixels> {
    let size = (width * height * 4) as usize;
    if size == 0 || mask.len() < size * if color.is_some() { 1 } else { 2 } {
        return None;
    }
    let masked = |index: usize| mask[index * 4] != 0;
    let data = match color {
        Some(mut data) => {
            data.truncate(size);
            if data.len() < size {
                return None;
            }
            // Ícones antigos têm o canal alfa zerado e a forma só na máscara.
            let has_alpha = data.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
            for (index, pixel) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                if !has_alpha {
                    pixel[3] = if masked(index) { 0 } else { 255 };
                }
                let alpha = pixel[3] as u16;
                pixel[..3].iter_mut().for_each(|c| *c = (*c as u16 * alpha / 255) as u8);
            }
            data
        }
        None => (0..size / 4)
            .flat_map(|index| {
                let white = mask[size + index * 4] != 0;
                match (masked(index), white) {
                    (false, false) => [0, 0, 0, 255],
                    (false, true) => [255, 255, 255, 255],
                    (true, false) => [0; 4],
                    // Inverte o fundo; um cinza aparece nos dois temas.
                    (true, true) => [128, 128, 128, 255],
                }
            })
            .collect(),
    };
    Some(IconPixels { width, height, data })
}

// --- Avisos ---

/// Junta uma rajada de avisos em uma leitura: espera um instante de silêncio, com limite.
#[derive(Default)]
pub(super) struct Burst(Option<(Instant, Instant)>);

impl Burst {
    const QUIET: Duration = Duration::from_millis(200);
    const LIMIT: Duration = Duration::from_millis(1000);

    pub(super) fn note(&mut self, now: Instant) {
        let first = self.0.map_or(now, |(first, _)| first);
        self.0 = Some((first, now));
    }

    /// Quanto falta para ler; `None` sem nada pendente.
    pub(super) fn due_in(&self, now: Instant) -> Option<Duration> {
        let (first, last) = self.0?;
        Some((last + Self::QUIET).min(first + Self::LIMIT).saturating_duration_since(now))
    }

    /// Informa, uma única vez, que chegou a hora de ler.
    pub(super) fn take(&mut self, now: Instant) -> bool {
        let due = self.due_in(now) == Some(Duration::ZERO);
        if due {
            self.0 = None;
        }
        due
    }
}

thread_local! {
    static BARS: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
    static CHANGED: Cell<bool> = const { Cell::new(false) };
    static RESTARTED: Cell<bool> = const { Cell::new(false) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

/// Ligação com o Explorer atual: avisos das barras e espera pelo fim do processo.
struct Session {
    hooks: Vec<HWINEVENTHOOK>,
    explorer: Option<HANDLE>,
}

impl Session {
    fn open() -> Self {
        let bars = toolbars();
        BARS.set(bars.iter().map(|bar| bar.0 as isize).collect());
        let mut threads = Vec::new();
        for bar in bars {
            let mut process = 0;
            let thread = unsafe { GetWindowThreadProcessId(bar, Some(&mut process)) };
            if thread != 0 && !threads.contains(&(process, thread)) {
                threads.push((process, thread));
            }
        }
        // Os intervalos pulam a mudança de posição, que não interessa e é frequente.
        let ranges = [
            (EVENT_OBJECT_CREATE, EVENT_OBJECT_REORDER),
            (EVENT_OBJECT_STATECHANGE, EVENT_OBJECT_STATECHANGE),
            (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
        ];
        let mut hooks = Vec::new();
        for &(process, thread) in &threads {
            for (first, last) in ranges {
                let flags = WINEVENT_OUTOFCONTEXT;
                let hook =
                    unsafe { SetWinEventHook(first, last, None, Some(on_event), process, thread, flags) };
                if !hook.is_invalid() {
                    hooks.push(hook);
                }
            }
        }
        let explorer = threads
            .first()
            .and_then(|&(process, _)| unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, process) }.ok());
        Self { hooks, explorer }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            for &hook in &self.hooks {
                let _ = UnhookWinEvent(hook);
            }
            if let Some(explorer) = self.explorer {
                let _ = CloseHandle(explorer);
            }
        }
    }
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, _: u32, hwnd: HWND, _: i32, _: i32, _: u32, _: u32) {
    if BARS.with_borrow(|bars| bars.contains(&(hwnd.0 as isize))) {
        CHANGED.set(true);
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == TASKBAR_CREATED.get() {
        RESTARTED.set(true);
    } else if message == MSG_REFRESH {
        CHANGED.set(true);
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// Janela invisível que ouve o anúncio de uma nova barra de tarefas e os pedidos de leitura.
/// Precisa ser de nível superior: janelas só de mensagens não recebem anúncios gerais.
fn create_listener() {
    unsafe {
        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let class = w!("MacosGuiTray");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        });
        let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let instance = Some(instance.into());
        if let Ok(window) =
            CreateWindowExW(style, class, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, instance, None)
        {
            WINDOW.store(window.0 as isize, Ordering::Relaxed);
        }
    }
}

/// Processos donos dos ícones: se um morre, o Explorer não avisa até o mouse passar por cima.
fn owner_processes(owners: &[Owner]) -> Vec<HANDLE> {
    let mut ids = Vec::new();
    for owner in owners {
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(owner.hwnd(), Some(&mut process)) };
        if process != 0 && !ids.contains(&process) {
            ids.push(process);
        }
    }
    // Uma espera aceita 64 itens, contando o Explorer e a fila de mensagens.
    ids.into_iter()
        .filter_map(|id| unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, id) }.ok())
        .take(62)
        .collect()
}

fn close_all(handles: &mut Vec<HANDLE>) {
    for handle in handles.drain(..) {
        let _ = unsafe { CloseHandle(handle) };
    }
}

fn publish(processes: &mut Vec<HANDLE>) {
    let (icons, owners) = read_icons();
    close_all(processes);
    *processes = owner_processes(&owners);
    *OWNERS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = owners;
    STATE.set(icons);
}

fn watch() {
    create_listener();
    let mut session = Session::open();
    let mut processes = Vec::new();
    let mut burst = Burst::default();
    publish(&mut processes);
    loop {
        let mut handles = processes.clone();
        handles.extend(session.explorer);
        let timeout = burst.due_in(Instant::now()).map_or(INFINITE, |wait| wait.as_millis() as u32 + 1);
        let signaled =
            unsafe { MsgWaitForMultipleObjectsEx(Some(&handles), timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
        let index = signaled.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
        if index < processes.len() {
            // Um processo encerrado continua sinalizado: sai da espera já.
            let _ = unsafe { CloseHandle(processes.swap_remove(index)) };
            burst.note(Instant::now());
        } else if index < handles.len() {
            // O Explorer caiu; o novo se anuncia pela janela.
            if let Some(explorer) = session.explorer.take() {
                let _ = unsafe { CloseHandle(explorer) };
            }
            burst.note(Instant::now());
        }
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&message) };
        }
        if RESTARTED.take() {
            session = Session::open();
            burst.note(Instant::now());
        }
        if CHANGED.take() {
            burst.note(Instant::now());
        }
        if burst.take(Instant::now()) {
            publish(&mut processes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(window: u64, uid: u32, message: u32, version: u32, icon: u64) -> [u8; DATA_SIZE] {
        let mut bytes = [0; DATA_SIZE];
        bytes[..8].copy_from_slice(&window.to_le_bytes());
        bytes[8..12].copy_from_slice(&uid.to_le_bytes());
        bytes[12..16].copy_from_slice(&message.to_le_bytes());
        bytes[20..24].copy_from_slice(&version.to_le_bytes());
        bytes[24..].copy_from_slice(&icon.to_le_bytes());
        bytes
    }

    #[test]
    fn address_from_class_name() {
        assert_eq!(class_address("ATL:00007FFA21388280"), Some(0x7FFA_2138_8280));
        assert_eq!(class_address("Chrome_StatusTrayWindow"), None);
    }

    #[test]
    fn unknown_structure_is_rejected() {
        let (owner, icon) = parse_data(&data(0x1234, 7, 0x8001, 4, 0x55)).unwrap();
        assert_eq!(owner, Owner { window: 0x1234, uid: 7, message: 0x8001, version: 4 });
        assert_eq!((icon, owner.id()), (0x55, 0x1234_0000_0007));
        assert!(parse_data(&data(0, 7, 0x8001, 4, 0x55)).is_none());
        assert!(parse_data(&data(0x7ff6_1234_5678, 7, 0x8001, 4, 0x55)).is_none());
        assert!(parse_data(&data(0x1234, 7, 0x0010_0000, 4, 0x55)).is_none());
        assert!(parse_data(&data(0x1234, 7, 0x8001, 4, 0x7ff6_1234_5678)).is_none());
        assert_eq!(parse_data(&data(0x1234, 7, 0x8001, 99, 0)).unwrap().0.version, 3);
    }

    #[test]
    fn click_follows_the_owner_version() {
        let owner = Owner { window: 1, uid: 5, message: 0x8000, version: 0 };
        let old = click_messages(owner, Button::Left, (10, 20));
        assert_eq!(old, [(5, WM_LBUTTONDOWN as isize), (5, WM_LBUTTONUP as isize)]);
        let three = click_messages(Owner { version: 3, ..owner }, Button::Right, (10, 20));
        assert_eq!(three.len(), 3);
        assert_eq!(three[2], (5, WM_CONTEXTMENU as isize));
        let four = click_messages(Owner { version: 4, ..owner }, Button::Left, (-10, 20));
        assert_eq!(four.len(), 3);
        let (point, event) = four[2];
        assert_eq!((point & 0xffff, point >> 16), ((-10i16 as u16) as usize, 20));
        assert_eq!(event as u32, NIN_SELECT | 5 << 16);
    }

    #[test]
    fn icon_with_alpha_is_premultiplied() {
        let color = vec![200, 100, 50, 128, 9, 9, 9, 0];
        let icon = compose(2, 1, Some(color), &[0; 8]).unwrap();
        assert_eq!(icon.data, [100, 50, 25, 128, 0, 0, 0, 0]);
    }

    #[test]
    fn icon_without_alpha_uses_the_mask() {
        let color = vec![200, 100, 50, 0, 200, 100, 50, 0];
        let mask = [0, 0, 0, 0, 255, 255, 255, 0];
        let icon = compose(2, 1, Some(color), &mask).unwrap();
        assert_eq!(icon.data, [200, 100, 50, 255, 0, 0, 0, 0]);
    }

    #[test]
    fn monochrome_icon_has_two_masks() {
        let (black, white) = ([0u8, 0, 0, 0], [255u8, 255, 255, 0]);
        // Metade de cima: transparência. Metade de baixo: desenho.
        let mask = [black, black, white, white, black, white, black, white].concat();
        let icon = compose(4, 1, None, &mask).unwrap();
        let expected = [[0, 0, 0, 255], [255; 4], [0; 4], [128, 128, 128, 255]].concat();
        assert_eq!(icon.data, expected);
        assert!(compose(4, 1, None, &mask[..16]).is_none());
    }

    #[test]
    fn burst_waits_for_quiet_but_not_forever() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut burst = Burst::default();
        assert_eq!(burst.due_in(start), None);
        burst.note(at(0));
        burst.note(at(150));
        assert!(!burst.take(at(300)));
        assert!(burst.take(at(350)));
        assert!(!burst.take(at(999)));
        for ms in (1000..2500).step_by(100) {
            burst.note(at(ms));
            if burst.take(at(ms)) {
                assert_eq!(ms, 2000);
                return;
            }
        }
        panic!("rajada contínua nunca foi lida");
    }

    /// Só lê a bandeja real e imprime contagens: `cargo test -- --ignored --nocapture real_tray`.
    #[test]
    #[ignore]
    fn real_tray() {
        let bars = toolbars();
        println!("barras: {}", bars.len());
        for &bar in &bars {
            let Some(remote) = Remote::new(bar) else {
                println!("sem acesso à memória do Explorer");
                continue;
            };
            let count = remote.ask(TB_BUTTONCOUNT, 0, 0).unwrap_or(0);
            drop(remote);
            let buttons = read_toolbar(bar);
            let dead = buttons.iter().filter(|b| icon_pixels(HICON(b.icon as _)).is_none()).count();
            let versions: Vec<_> = buttons.iter().map(|b| b.owner.version).collect();
            println!(
                "botões: {count}, aceitos: {}, sem imagem: {dead}, versões: {versions:?}",
                buttons.len()
            );
        }
        start();
        std::thread::sleep(Duration::from_secs(2));
        let icons = state();
        let sizes: Vec<_> =
            icons.iter().filter_map(|i| i.image.as_ref().map(|p| (p.width, p.height))).collect();
        let lengths: Vec<_> = icons.iter().map(|i| i.tooltip.chars().count()).collect();
        // Porcentagem de pixels visíveis: 0 ou 100 em todos indicaria conversão errada.
        let visible: Vec<_> = icons
            .iter()
            .filter_map(|i| i.image.as_ref())
            .map(|p| p.data.chunks(4).filter(|c| c[3] > 0).count() * 400 / p.data.len())
            .collect();
        println!("ícones: {}, tamanhos: {sizes:?}, visíveis (%): {visible:?}", icons.len());
        println!("letras das dicas: {lengths:?}");
    }
}
