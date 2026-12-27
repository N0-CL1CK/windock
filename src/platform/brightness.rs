//! Brilho dos monitores que aceitam controle por software: DDC/CI nos externos e WMI na tela de
//! notebook. O DDC/CI é lento e às vezes não responde, por isso tudo roda em uma thread própria.

use super::shared::Shared;
use std::{
    collections::{BTreeMap, HashMap},
    sync::{
        OnceLock,
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};
use windows::Win32::{
    Devices::Display::*,
    Foundation::*,
    Graphics::Gdi::*,
    System::{Com::*, LibraryLoader::GetModuleHandleW, Rpc::*, Variant::VARIANT, Wmi::*},
    UI::WindowsAndMessaging::*,
};
use windows::core::{BOOL, BSTR, HSTRING, PCWSTR, Result, w};

#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    pub name: String,
    /// De 0 a 1.
    pub level: f32,
}

static STATE: Shared<Vec<Monitor>> = Shared::new(Vec::new());
static SERVICE: OnceLock<Sender<Message>> = OnceLock::new();

/// Um monitor recém-ligado demora a responder.
const SETTLE: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Message {
    Set(usize, f32),
    /// Os monitores mudaram.
    Rescan,
    /// O Windows mudou o brilho da tela do notebook, em porcentagem.
    Panel(u8),
}

pub fn start() {
    let (sender, receiver) = channel();
    if SERVICE.set(sender).is_err() {
        return;
    }
    std::thread::spawn(move || {
        if let Err(error) = run(receiver) {
            eprintln!("brilho indisponível: {error}");
        }
    });
    std::thread::spawn(|| {
        if let Err(error) = watch_displays() {
            eprintln!("mudanças de monitor não serão percebidas: {error}");
        }
    });
}

pub fn state() -> Vec<Monitor> {
    STATE.get()
}

/// `index` é a posição em `state()`.
pub fn set(index: usize, level: f32) {
    let mut monitors = STATE.get();
    let Some(monitor) = monitors.get_mut(index).filter(|_| level.is_finite()) else { return };
    monitor.level = level.clamp(0.0, 1.0);
    let level = monitor.level;
    // Mostra o pedido na hora: o monitor pode levar centenas de milissegundos.
    STATE.set(monitors);
    send(Message::Set(index, level));
}

fn send(message: Message) {
    if let Some(service) = SERVICE.get() {
        let _ = service.send(message);
    }
}

#[derive(Debug, Default, PartialEq)]
struct Batch {
    /// Só o último valor pedido para cada monitor.
    levels: BTreeMap<usize, f32>,
    rescan: bool,
    panel: Option<u8>,
}

fn merge(messages: impl Iterator<Item = Message>) -> Batch {
    let mut batch = Batch::default();
    for message in messages {
        match message {
            Message::Set(index, level) => {
                batch.levels.insert(index, level);
            }
            Message::Rescan => batch.rescan = true,
            Message::Panel(percent) => batch.panel = Some(percent),
        }
    }
    batch
}

/// Posição entre o mínimo e o máximo do monitor, de 0 a 1.
fn fraction(value: u32, min: u32, max: u32) -> f32 {
    let range = max.saturating_sub(min).max(1);
    (value.saturating_sub(min) as f32 / range as f32).min(1.0)
}

fn raw(level: f32, min: u32, max: u32) -> u32 {
    min + (level.clamp(0.0, 1.0) * max.saturating_sub(min) as f32).round() as u32
}

/// Numera os nomes repetidos, para dois monitores iguais não se confundirem.
fn number_duplicates(names: &mut [String]) {
    let original = names.to_vec();
    for (i, name) in names.iter_mut().enumerate() {
        if original.iter().filter(|other| **other == original[i]).count() > 1 {
            let number = original[..=i].iter().filter(|other| **other == original[i]).count();
            *name = format!("{name} {number}");
        }
    }
}

/// Monitor físico aberto para DDC/CI.
struct Ddc {
    handle: HANDLE,
    min: u32,
    max: u32,
}

impl Drop for Ddc {
    fn drop(&mut self) {
        let _ = unsafe { DestroyPhysicalMonitor(self.handle) };
    }
}

enum Control {
    Ddc(Ddc),
    /// Tela de notebook: o serviço do WMI e o caminho do objeto que altera o brilho.
    Panel(IWbemServices, BSTR),
}

struct Screen {
    monitor: Monitor,
    control: Control,
}

impl Screen {
    fn write(&self, level: f32) -> bool {
        match &self.control {
            Control::Ddc(ddc) => unsafe {
                SetMonitorBrightness(ddc.handle, raw(level, ddc.min, ddc.max)) != 0
            },
            Control::Panel(services, path) => write_panel(services, path, raw(level, 0, 100) as u8)
                .inspect_err(|error| eprintln!("brilho não alterado: {error}"))
                .is_ok(),
        }
    }
}

/// Informa se algum monitor recusou.
fn apply(screens: &mut [Screen], levels: &BTreeMap<usize, f32>) -> bool {
    let mut failed = false;
    for (&index, &level) in levels {
        let Some(screen) = screens.get_mut(index) else { continue };
        if screen.write(level) {
            screen.monitor.level = level;
        } else {
            failed = true;
        }
    }
    failed
}

fn publish(screens: &[Screen]) {
    STATE.set(screens.iter().map(|screen| screen.monitor.clone()).collect());
}

fn run(receiver: Receiver<Message>) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
    let wmi = connect().inspect_err(|error| eprintln!("WMI indisponível: {error}")).ok();
    let mut screens = scan(wmi.as_ref());
    publish(&screens);
    let mut watching_panel = false;
    loop {
        if !watching_panel && screens.iter().any(|screen| matches!(screen.control, Control::Panel(..))) {
            watching_panel = true;
            std::thread::spawn(|| {
                if let Err(error) = watch_panel() {
                    eprintln!("o brilho mudado pelo teclado não será percebido: {error}");
                }
            });
        }
        let Ok(first) = receiver.recv() else { return Ok(()) };
        let batch = merge(std::iter::once(first).chain(receiver.try_iter()));
        // Os índices valem para a lista que está na tela, então os pedidos vêm antes da busca.
        let failed = apply(&mut screens, &batch.levels);
        if let Some(percent) = batch.panel
            && let Some((index, screen)) = screens
                .iter_mut()
                .enumerate()
                .find(|(_, screen)| matches!(screen.control, Control::Panel(..)))
            // Um aviso atrasado não desfaz um pedido mais novo.
            && !batch.levels.contains_key(&index)
        {
            screen.monitor.level = fraction(percent.into(), 0, 100);
            publish(&screens);
        }
        if batch.rescan || failed {
            if batch.rescan {
                std::thread::sleep(SETTLE);
            }
            // Avisos repetidos durante a espera já são atendidos por esta busca.
            apply(&mut screens, &merge(receiver.try_iter()).levels);
            screens.clear();
            screens = scan(wmi.as_ref());
            // A busca é lenta: pedidos feitos durante ela valem sobre o que foi lido.
            let late = merge(receiver.try_iter());
            apply(&mut screens, &late.levels);
            publish(&screens);
            if late.rescan {
                send(Message::Rescan);
            }
        }
    }
}

/// Tela de notebook primeiro, depois os monitores da esquerda para a direita.
fn scan(wmi: Option<&IWbemServices>) -> Vec<Screen> {
    let mut screens: Vec<Screen> = wmi.and_then(panel).into_iter().collect();
    let external = screens.len();
    let names = friendly_names();
    for (handle, info) in monitors() {
        let name = names.get(&text(&info.szDevice));
        screens.extend(physical(handle, name.map(String::as_str)));
    }
    let mut labels: Vec<String> =
        screens[external..].iter().map(|screen| screen.monitor.name.clone()).collect();
    number_duplicates(&mut labels);
    for (screen, label) in screens[external..].iter_mut().zip(labels) {
        screen.monitor.name = label;
    }
    screens
}

fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}

fn monitors() -> Vec<(HMONITOR, MONITORINFOEXW)> {
    unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        let list = unsafe { &mut *(list.0 as *mut Vec<(HMONITOR, MONITORINFOEXW)>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast()) }.as_bool() {
            list.push((monitor, info));
        }
        true.into()
    }
    let mut list: Vec<(HMONITOR, MONITORINFOEXW)> = Vec::new();
    let data = LPARAM(&raw mut list as isize);
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(collect), data) };
    list.sort_by_key(|(_, info)| (info.monitorInfo.rcMonitor.left, info.monitorInfo.rcMonitor.top));
    list
}

/// Nome do modelo de cada saída de vídeo ativa. A descrição do DDC/CI costuma ser genérica.
fn friendly_names() -> HashMap<String, String> {
    let mut names = HashMap::new();
    unsafe {
        let (mut path_count, mut mode_count) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count).is_err() {
            return names;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        let query = QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            None,
        );
        if query.is_err() {
            return names;
        }
        for path in paths.iter().take(path_count as usize) {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            if DisplayConfigGetDeviceInfo(&mut source.header) == 0
                && DisplayConfigGetDeviceInfo(&mut target.header) == 0
            {
                let name = text(&target.monitorFriendlyDeviceName);
                if !name.is_empty() {
                    names.insert(text(&source.viewGdiDeviceName), name);
                }
            }
        }
    }
    names
}

/// Os monitores físicos de uma saída que respondem pelo brilho.
fn physical(monitor: HMONITOR, name: Option<&str>) -> Vec<Screen> {
    let mut count = 0;
    if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count) }.is_err() {
        return Vec::new();
    }
    let mut list = vec![PHYSICAL_MONITOR::default(); count as usize];
    if unsafe { GetPhysicalMonitorsFromHMONITOR(monitor, &mut list) }.is_err() {
        return Vec::new();
    }
    let screen = |physical: PHYSICAL_MONITOR| {
        let handle = physical.hPhysicalMonitor;
        let description = physical.szPhysicalMonitorDescription;
        // Criado antes da leitura para o identificador ser fechado mesmo se ela falhar.
        let mut ddc = Ddc { handle, min: 0, max: 0 };
        let mut current = 0;
        // A primeira resposta do DDC/CI às vezes se perde.
        let answered = (0..2)
            .any(|_| unsafe { GetMonitorBrightness(handle, &mut ddc.min, &mut current, &mut ddc.max) != 0 });
        if !answered || ddc.max <= ddc.min {
            return None;
        }
        let name = name.map(str::to_owned).unwrap_or_else(|| {
            let description = text(&description);
            let generic = description.is_empty() || description.contains("PnP");
            if generic { "Monitor".into() } else { description }
        });
        let level = fraction(current, ddc.min, ddc.max);
        Some(Screen { monitor: Monitor { name, level }, control: Control::Ddc(ddc) })
    };
    list.into_iter().filter_map(screen).collect()
}

fn connect() -> Result<IWbemServices> {
    let empty = BSTR::new();
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let namespace = BSTR::from("root\\WMI");
        let services =
            locator.ConnectServer(&namespace, &empty, &empty, &empty, 0, &empty, None::<&IWbemContext>)?;
        CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        Ok(services)
    }
}

const STREAM: WBEM_GENERIC_FLAG_TYPE =
    WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_FORWARD_ONLY.0 | WBEM_FLAG_RETURN_IMMEDIATELY.0);

/// Próximo objeto de uma consulta, esperando o quanto for preciso.
fn next(objects: &IEnumWbemClassObject) -> Option<IWbemClassObject> {
    let mut object = [None];
    let mut returned = 0;
    unsafe { objects.Next(WBEM_INFINITE, &mut object, &mut returned) }.ok().ok()?;
    let [object] = object;
    object
}

fn first(services: &IWbemServices, query: &str) -> Option<IWbemClassObject> {
    let (language, query) = (BSTR::from("WQL"), BSTR::from(query));
    let objects = unsafe { services.ExecQuery(&language, &query, STREAM, None::<&IWbemContext>) };
    next(&objects.ok()?)
}

fn property(object: &IWbemClassObject, name: PCWSTR) -> Option<VARIANT> {
    let mut value = VARIANT::default();
    unsafe { object.Get(name, 0, &mut value, None, None) }.ok()?;
    Some(value)
}

fn percent(object: &IWbemClassObject, name: PCWSTR) -> Option<u32> {
    u32::try_from(&property(object, name)?).ok()
}

/// A tela do notebook; `None` em computadores de mesa.
fn panel(services: &IWbemServices) -> Option<Screen> {
    let reading = first(services, "SELECT * FROM WmiMonitorBrightness WHERE Active=TRUE")?;
    let level = fraction(percent(&reading, w!("CurrentBrightness"))?, 0, 100);
    let methods = first(services, "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE")?;
    let path = BSTR::try_from(&property(&methods, w!("__PATH"))?).ok()?;
    let monitor = Monitor { name: "Tela do notebook".into(), level };
    Some(Screen { monitor, control: Control::Panel(services.clone(), path) })
}

const SET_METHOD: &str = "WmiSetBrightness";

/// Parâmetros de `WmiSetBrightness`; montá-los não altera nada.
fn brightness_arguments(services: &IWbemServices, percent: u8) -> Result<IWbemClassObject> {
    unsafe {
        let mut class = None;
        let name = BSTR::from("WmiMonitorBrightnessMethods");
        let flags = WBEM_FLAG_RETURN_WBEM_COMPLETE;
        services.GetObject(&name, flags, None::<&IWbemContext>, Some(&mut class), None)?;
        let mut signature = None;
        class.ok_or(E_FAIL)?.GetMethod(&HSTRING::from(SET_METHOD), 0, &mut signature, &mut None)?;
        let arguments = signature.ok_or(E_FAIL)?.SpawnInstance(0)?;
        arguments.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
        arguments.Put(w!("Brightness"), 0, &VARIANT::from(percent), 0)?;
        Ok(arguments)
    }
}

fn write_panel(services: &IWbemServices, path: &BSTR, percent: u8) -> Result<()> {
    let arguments = brightness_arguments(services, percent)?;
    let method = BSTR::from(SET_METHOD);
    let flags = WBEM_FLAG_RETURN_WBEM_COMPLETE;
    unsafe { services.ExecMethod(path, &method, flags, None::<&IWbemContext>, &arguments, None, None) }
}

/// Repassa as mudanças de brilho feitas fora daqui, como pelas teclas do notebook.
fn watch_panel() -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
    let services = connect()?;
    let (language, query) = (BSTR::from("WQL"), BSTR::from("SELECT * FROM WmiMonitorBrightnessEvent"));
    let events = unsafe { services.ExecNotificationQuery(&language, &query, STREAM, None::<&IWbemContext>)? };
    while let Some(event) = next(&events) {
        if let Some(value) = percent(&event, w!("Brightness")) {
            send(Message::Panel(value.min(100) as u8));
        }
    }
    Ok(())
}

/// O aviso de mudança de monitores só chega a janelas, então há uma escondida para recebê-lo.
fn watch_displays() -> Result<()> {
    unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if msg == WM_DISPLAYCHANGE {
            send(Message::Rescan);
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("MacosGuiDisplays");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        });
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class,
            class,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?;
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_sends_only_the_last_value_of_each_monitor() {
        let messages = [
            Message::Set(0, 0.1),
            Message::Set(1, 0.9),
            Message::Panel(40),
            Message::Set(0, 0.2),
            Message::Set(0, 0.3),
        ];
        let batch = merge(messages.into_iter());
        assert_eq!(batch.levels, BTreeMap::from([(0, 0.3), (1, 0.9)]));
        assert_eq!((batch.rescan, batch.panel), (false, Some(40)));
        assert!(merge([Message::Rescan].into_iter()).rescan);
    }

    #[test]
    fn level_follows_the_monitor_range() {
        assert_eq!(fraction(60, 20, 100), 0.5);
        assert_eq!(raw(0.5, 20, 100), 60);
        assert_eq!((raw(-1.0, 20, 100), raw(2.0, 20, 100)), (20, 100));
        assert_eq!(fraction(10, 20, 100), 0.0);
        assert_eq!(fraction(5, 5, 5), 0.0);
    }

    #[test]
    fn identical_monitors_are_numbered() {
        let mut names = ["DELL".to_owned(), "LG".into(), "DELL".into()];
        number_duplicates(&mut names);
        assert_eq!(names, ["DELL 1", "LG", "DELL 2"]);
    }

    /// Só leitura, sem `start`, que abriria a janela escondida. Rode com
    /// `cargo test -- --ignored --nocapture real_brightness`.
    #[test]
    #[ignore]
    fn real_brightness() {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().unwrap();
        for (_, info) in monitors() {
            println!("saída: {}", text(&info.szDevice));
        }
        println!("nomes: {:?}", friendly_names());
        let wmi = connect().inspect_err(|error| println!("WMI: {error}")).ok();
        if let Some(wmi) = &wmi {
            let arguments = brightness_arguments(wmi, 50);
            println!("parâmetros do WMI: {:?}", arguments.map(|object| percent(&object, w!("Brightness"))));
        }
        let started = std::time::Instant::now();
        let found: Vec<Monitor> = scan(wmi.as_ref()).iter().map(|screen| screen.monitor.clone()).collect();
        println!("brilho em {:?}: {found:?}", started.elapsed());
    }
}
