//! Rádio Bluetooth.

use super::shared::Shared;
use std::sync::{
    OnceLock,
    mpsc::{Receiver, Sender, channel},
};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Foundation::TypedEventHandler;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::Result;

/// Ligado ou não; `None` se o computador não tem Bluetooth.
static STATE: Shared<Option<bool>> = Shared::new(None);
static SERVICE: OnceLock<Sender<Message>> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq)]
enum Message {
    Set(bool),
    Changed,
}

pub fn start() {
    let (sender, receiver) = channel();
    if SERVICE.set(sender.clone()).is_err() {
        return;
    }
    std::thread::spawn(move || {
        if let Err(error) = run(sender, receiver) {
            eprintln!("Bluetooth indisponível: {error}");
        }
    });
}

pub fn state() -> Option<bool> {
    STATE.get()
}

pub fn set_on(on: bool) {
    let Some(service) = SERVICE.get().filter(|_| STATE.get().is_some()) else { return };
    // Mostra o pedido na hora; o serviço confirma depois.
    STATE.set(Some(on));
    let _ = service.send(Message::Set(on));
}

/// O último pedido entre os acumulados.
fn requested(messages: impl Iterator<Item = Message>) -> Option<bool> {
    messages.fold(None, |last, message| if let Message::Set(on) = message { Some(on) } else { last })
}

fn switch(radio: &Radio, on: bool) -> Result<()> {
    let state = if on { RadioState::On } else { RadioState::Off };
    let access = radio.SetStateAsync(state)?.join()?;
    if access != RadioAccessStatus::Allowed {
        eprintln!("o Windows negou a mudança do Bluetooth: {access:?}");
    }
    Ok(())
}

fn run(sender: Sender<Message>, receiver: Receiver<Message>) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
    let radios = Radio::GetRadiosAsync()?.join()?;
    let Some(radio) =
        radios.into_iter().find(|radio| radio.Kind().is_ok_and(|kind| kind == RadioKind::Bluetooth))
    else {
        return Ok(());
    };
    radio.StateChanged(&TypedEventHandler::new(move |_, _| {
        let _ = sender.send(Message::Changed);
        Ok(())
    }))?;
    let read = || radio.State().ok().map(|state| state == RadioState::On);
    STATE.set(read());
    while let Ok(first) = receiver.recv() {
        if let Some(on) = requested(std::iter::once(first).chain(receiver.try_iter()))
            && let Err(error) = switch(&radio, on)
        {
            eprintln!("Bluetooth não alterado: {error}");
        }
        STATE.set(read());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_request_wins() {
        let messages = [Message::Set(true), Message::Changed, Message::Set(false), Message::Changed];
        assert_eq!(requested(messages.into_iter()), Some(false));
        assert_eq!(requested([Message::Changed].into_iter()), None);
    }

    /// Só leitura. `cargo test -- --ignored --nocapture real_bluetooth`
    #[test]
    #[ignore]
    fn real_bluetooth() {
        start();
        std::thread::sleep(std::time::Duration::from_secs(2));
        println!("Bluetooth ligado: {:?}", state());
    }
}
