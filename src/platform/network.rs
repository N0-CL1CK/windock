//! Conexão de rede e Wi-Fi.

use super::shared::Shared;
use std::{
    ffi::c_void,
    sync::{
        OnceLock,
        mpsc::{self, Receiver, Sender},
    },
};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Foundation::TypedEventHandler;
use windows::Networking::Connectivity::{
    ConnectionProfile, NetworkInformation, NetworkStatusChangedEventHandler,
};
use windows::Win32::{
    Foundation::HANDLE,
    NetworkManagement::WiFi::*,
    System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
};
use windows::core::Result;

#[derive(Debug, Clone, PartialEq)]
pub enum Connection {
    Offline,
    Ethernet,
    Wifi {
        name: String,
        /// Força do sinal, de 0 a 4.
        bars: u8,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub connection: Connection,
    /// Rádio Wi-Fi ligado; `None` se o computador não tem Wi-Fi.
    pub wifi: Option<bool>,
}

static STATE: Shared<State> = Shared::new(State { connection: Connection::Offline, wifi: None });
static COMMANDS: OnceLock<Sender<Command>> = OnceLock::new();

enum Command {
    /// Algo mudou na rede.
    Refresh,
    /// Um adaptador Wi-Fi entrou ou saiu.
    Rescan,
    SetWifi(bool),
}

pub fn start() {
    let (sender, commands) = mpsc::channel();
    if COMMANDS.set(sender.clone()).is_ok() {
        std::thread::spawn(move || serve(sender, commands));
    }
}

pub fn state() -> State {
    STATE.get()
}

pub fn set_wifi(on: bool) {
    if let Some(sender) = COMMANDS.get() {
        // Mostra o pedido na hora; o serviço confirma depois.
        let state = STATE.get();
        STATE.set(State { wifi: state.wifi.map(|_| on), ..state });
        let _ = sender.send(Command::SetWifi(on));
    }
}

/// Thread do serviço: dorme até um aviso do Windows ou um comando.
fn serve(sender: Sender<Command>, commands: Receiver<Command>) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let changed = sender.clone();
    let handler = NetworkStatusChangedEventHandler::new(move |_| {
        let _ = changed.send(Command::Refresh);
        Ok(())
    });
    if let Err(error) = NetworkInformation::NetworkStatusChanged(&handler) {
        eprintln!("sem avisos de rede: {error}");
    }
    watch_wlan(sender.clone());
    let mut radios = wifi_radios(&sender);
    loop {
        let wifi = (!radios.is_empty()).then(|| radios.iter().any(|r| r.State() == Ok(RadioState::On)));
        STATE.set(State { connection: connection(), wifi });
        let Ok(mut command) = commands.recv() else { return };
        // Junta rajadas de avisos em uma só leitura.
        loop {
            match command {
                Command::Refresh => {}
                Command::Rescan => radios = wifi_radios(&sender),
                Command::SetWifi(on) => switch(&radios, on),
            }
            let Ok(next) = commands.try_recv() else { break };
            command = next;
        }
    }
}

/// Rádios Wi-Fi presentes, cada um avisando quando é ligado ou desligado.
fn wifi_radios(sender: &Sender<Command>) -> Vec<Radio> {
    let Ok(all) = Radio::GetRadiosAsync().and_then(|operation| operation.join()) else { return Vec::new() };
    let radios: Vec<Radio> = all.into_iter().filter(|radio| radio.Kind() == Ok(RadioKind::WiFi)).collect();
    for radio in &radios {
        let changed = sender.clone();
        let _ = radio.StateChanged(&TypedEventHandler::new(move |_, _| {
            let _ = changed.send(Command::Refresh);
            Ok(())
        }));
    }
    radios
}

fn switch(radios: &[Radio], on: bool) {
    let state = if on { RadioState::On } else { RadioState::Off };
    // O Windows exige o pedido antes de deixar mudar um rádio.
    let _ = Radio::RequestAccessAsync().and_then(|operation| operation.join());
    for radio in radios {
        match radio.SetStateAsync(state).and_then(|operation| operation.join()) {
            Ok(RadioAccessStatus::Allowed) => {}
            other => eprintln!("Wi-Fi não alterado: {other:?}"),
        }
    }
}

fn connection() -> Connection {
    // Sem nenhuma conexão com a internet, o Windows devolve um perfil nulo, que vira erro.
    NetworkInformation::GetInternetConnectionProfile()
        .and_then(|profile| describe(&profile))
        .unwrap_or(Connection::Offline)
}

fn describe(profile: &ConnectionProfile) -> Result<Connection> {
    if !profile.IsWlanConnectionProfile()? {
        return Ok(Connection::Ethernet);
    }
    let ssid = profile.WlanConnectionProfileDetails().and_then(|details| details.GetConnectedSsid());
    let name = match ssid {
        Ok(ssid) if !ssid.is_empty() => ssid,
        _ => profile.ProfileName()?,
    };
    let bars = profile.GetSignalBars().and_then(|bars| bars.Value()).unwrap_or(0);
    Ok(Connection::Wifi { name: name.to_string_lossy(), bars: four_bars(bars) })
}

/// O Windows mede de 0 a 5; a interface usa de 0 a 4.
fn four_bars(bars: u8) -> u8 {
    (bars.min(5) * 4 + 2) / 5
}

/// Avisos de sinal e de adaptador. Sem o serviço WLAN não há o que observar.
fn watch_wlan(sender: Sender<Command>) {
    let (mut version, mut client) = (0, HANDLE::default());
    if unsafe { WlanOpenHandle(2, None, &mut version, &mut client) } != 0 {
        return;
    }
    // O registro vale até o processo terminar, por isso o contexto nunca é liberado.
    let context: *const Sender<Command> = Box::leak(Box::new(sender));
    let sources = WLAN_NOTIFICATION_SOURCE_ACM | WLAN_NOTIFICATION_SOURCE_MSM;
    let context = Some(context.cast::<c_void>());
    unsafe { WlanRegisterNotification(client, sources, true, Some(on_wlan), context, None, None) };
}

unsafe extern "system" fn on_wlan(data: *mut L2_NOTIFICATION_DATA, context: *mut c_void) {
    let (data, sender) = unsafe { (data.as_ref(), context.cast::<Sender<Command>>().as_ref()) };
    let (Some(data), Some(sender)) = (data, sender) else { return };
    let code = data.NotificationCode as i32;
    let adapters = [wlan_notification_acm_interface_arrival.0, wlan_notification_acm_interface_removal.0];
    let rescan = data.NotificationSource == WLAN_NOTIFICATION_SOURCE_ACM && adapters.contains(&code);
    let _ = sender.send(if rescan { Command::Rescan } else { Command::Refresh });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_is_scaled_to_four_bars() {
        assert_eq!([0, 1, 2, 3, 4, 5, 9].map(four_bars), [0, 1, 2, 2, 3, 4, 4]);
    }

    /// Só lê: `cargo test -- --ignored --nocapture real_network`.
    #[test]
    #[ignore]
    fn real_network() {
        start();
        std::thread::sleep(std::time::Duration::from_secs(3));
        println!("rede: {:?}", state());
    }
}
