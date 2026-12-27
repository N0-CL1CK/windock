//! Volume da saída de som padrão.

use super::shared::Shared;
use std::sync::{
    OnceLock,
    mpsc::{Sender, channel},
};
use windows::Win32::{
    Foundation::PROPERTYKEY,
    Media::Audio::{Endpoints::*, *},
    System::Com::*,
};
use windows::core::{GUID, PCWSTR, Result, implement};

#[derive(Debug, Clone, PartialEq)]
pub struct State {
    /// De 0 a 1.
    pub volume: f32,
    pub muted: bool,
    pub device: String,
}

static STATE: Shared<Option<State>> = Shared::new(None);
static SERVICE: OnceLock<Sender<Message>> = OnceLock::new();

/// Nome que o Windows mostra para o dispositivo (`PKEY_Device_FriendlyName`).
const FRIENDLY_NAME: PROPERTYKEY =
    PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };

#[derive(Debug, Clone, Copy, PartialEq)]
enum Message {
    Volume(f32),
    Muted(bool),
    /// O volume ou o mudo mudou no Windows.
    Changed,
    /// Outra saída passou a ser a padrão, ou não há mais nenhuma.
    Device,
}

pub fn start() {
    let (sender, receiver) = channel();
    if SERVICE.set(sender.clone()).is_err() {
        return;
    }
    std::thread::spawn(move || {
        if let Err(error) = run(sender, receiver) {
            eprintln!("som indisponível: {error}");
        }
    });
}

/// `None` se não há saída de som.
pub fn state() -> Option<State> {
    STATE.get()
}

pub fn set_volume(volume: f32) {
    if !volume.is_finite() {
        return;
    }
    let volume = volume.clamp(0.0, 1.0);
    show(|state| state.volume = volume);
    send(Message::Volume(volume));
}

pub fn set_muted(muted: bool) {
    show(|state| state.muted = muted);
    send(Message::Muted(muted));
}

/// Mostra o pedido na hora; o serviço confirma depois.
fn show(change: impl FnOnce(&mut State)) {
    if let Some(mut state) = STATE.get() {
        change(&mut state);
        STATE.set(Some(state));
    }
}

fn send(message: Message) {
    if let Some(service) = SERVICE.get() {
        let _ = service.send(message);
    }
}

/// O que resta fazer depois de juntar os avisos acumulados.
#[derive(Debug, Default, PartialEq)]
struct Batch {
    volume: Option<f32>,
    muted: Option<bool>,
    reopen: bool,
}

fn merge(messages: impl Iterator<Item = Message>) -> Batch {
    let mut batch = Batch::default();
    for message in messages {
        match message {
            Message::Volume(volume) => batch.volume = Some(volume),
            Message::Muted(muted) => batch.muted = Some(muted),
            Message::Device => batch.reopen = true,
            Message::Changed => {}
        }
    }
    batch
}

/// Os avisos chegam em threads do Core Audio, que não podem chamar a API de volta nem esperar.
#[implement(IAudioEndpointVolumeCallback)]
struct VolumeWatcher(Sender<Message>);

impl IAudioEndpointVolumeCallback_Impl for VolumeWatcher_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        let _ = self.0.send(Message::Changed);
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceWatcher(Sender<Message>);

impl IMMNotificationClient_Impl for DeviceWatcher_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eConsole {
            let _ = self.0.send(Message::Device);
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, key: &PROPERTYKEY) -> Result<()> {
        if *key == FRIENDLY_NAME {
            let _ = self.0.send(Message::Device);
        }
        Ok(())
    }
}

/// A saída padrão aberta, com o aviso de volume registrado enquanto existir.
struct Output {
    volume: IAudioEndpointVolume,
    watcher: IAudioEndpointVolumeCallback,
    name: String,
}

impl Output {
    fn open(devices: &IMMDeviceEnumerator, sender: &Sender<Message>) -> Option<Self> {
        unsafe {
            let device = devices.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
            let watcher: IAudioEndpointVolumeCallback = VolumeWatcher(sender.clone()).into();
            if let Err(error) = volume.RegisterControlChangeNotify(&watcher) {
                eprintln!("volume sem aviso de mudança: {error}");
            }
            Some(Self { volume, watcher, name: name(&device).unwrap_or_else(|| "Saída de som".into()) })
        }
    }

    fn read(&self) -> Option<State> {
        unsafe {
            Some(State {
                volume: self.volume.GetMasterVolumeLevelScalar().ok()?.clamp(0.0, 1.0),
                muted: self.volume.GetMute().ok()?.as_bool(),
                device: self.name.clone(),
            })
        }
    }

    fn apply(&self, batch: &Batch) {
        unsafe {
            if let Some(volume) = batch.volume
                && let Err(error) = self.volume.SetMasterVolumeLevelScalar(volume, std::ptr::null())
            {
                eprintln!("volume não alterado: {error}");
            }
            if let Some(muted) = batch.muted
                && let Err(error) = self.volume.SetMute(muted, std::ptr::null())
            {
                eprintln!("mudo não alterado: {error}");
            }
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        let _ = unsafe { self.volume.UnregisterControlChangeNotify(&self.watcher) };
    }
}

fn name(device: &IMMDevice) -> Option<String> {
    unsafe {
        let properties = device.OpenPropertyStore(STGM_READ).ok()?;
        let name = properties.GetValue(&FRIENDLY_NAME).ok()?.to_string();
        (!name.is_empty()).then_some(name)
    }
}

fn run(sender: Sender<Message>, receiver: std::sync::mpsc::Receiver<Message>) -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let client: IMMNotificationClient = DeviceWatcher(sender.clone()).into();
        devices.RegisterEndpointNotificationCallback(&client)?;
        let mut output = Output::open(&devices, &sender);
        STATE.set(output.as_ref().and_then(Output::read));
        while let Ok(first) = receiver.recv() {
            let batch = merge(std::iter::once(first).chain(receiver.try_iter()));
            // Os pedidos valem para a saída que estava na tela.
            if let Some(output) = &output {
                output.apply(&batch);
            }
            if batch.reopen {
                drop(output.take());
                output = Output::open(&devices, &sender);
            }
            STATE.set(output.as_ref().and_then(Output::read));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_request_of_a_drag_is_sent() {
        let messages = [
            Message::Volume(0.1),
            Message::Changed,
            Message::Muted(false),
            Message::Volume(0.2),
            Message::Volume(0.3),
        ];
        let batch = merge(messages.into_iter());
        assert_eq!(batch, Batch { volume: Some(0.3), muted: Some(false), reopen: false });
    }

    #[test]
    fn notices_alone_change_nothing() {
        assert_eq!(merge([Message::Changed].into_iter()), Batch::default());
        assert!(merge([Message::Changed, Message::Device].into_iter()).reopen);
    }

    /// Só leitura. `cargo test -- --ignored --nocapture real_audio`
    #[test]
    #[ignore]
    fn real_audio() {
        start();
        std::thread::sleep(std::time::Duration::from_secs(1));
        println!("som: {:?}", state());
    }
}
