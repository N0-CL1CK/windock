//! Inicialização e loop de mensagens de todas as janelas.

use crate::{bar, config::Config, dock, lamp, platform, render, ui};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

pub fn run() -> Result<()> {
    let config = Config::load().unwrap_or_else(|error| {
        eprintln!("configuração ignorada: {error}");
        Config::default()
    });
    render::set_font(&config.appearance.font);
    let bar = bar::create(&config.bar)?;
    platform::start_services();
    dock::open(config, bar)?;
    message_loop();
    // Nesta ordem e antes de sair da thread: liberados só no fim dela, os objetos gráficos derrubam
    // o programa.
    lamp::close();
    platform::thumbnail::shutdown();
    dock::close();
    ui::shutdown();
    render::shutdown();
    Ok(())
}

/// Atende as janelas até o programa ser encerrado.
pub fn message_loop() {
    let mut message = MSG::default();
    loop {
        unsafe {
            if !dock::animating() && !lamp::animating() && !ui::needs_frame() {
                // Dorme até o próximo aviso do Windows.
                if GetMessageW(&mut message, None, 0, 0).0 <= 0 {
                    return;
                }
                DispatchMessageW(&message);
            }
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return;
                }
                DispatchMessageW(&message);
            }
        }
        dock::frame();
        lamp::frame();
        ui::frame();
    }
}
