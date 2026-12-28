pub mod appbar;
pub mod appearance;
pub mod audio;
pub mod autostart;
pub mod bluetooth;
pub mod brightness;
pub mod events;
pub mod explorer;
pub mod media;
pub mod monitors;
pub mod network;
pub mod notifications;
pub mod power;
pub mod shared;
pub mod shell;
pub mod shell_icons;
pub mod taskbar;
pub mod thumbnail;
pub mod toast;
pub mod trash;
pub mod tray;
pub mod windows;

/// Inicia os serviços que alimentam a barra. Nenhum deles bloqueia.
pub fn start_services() {
    appearance::start();
    power::start();
    network::start();
    audio::start();
    brightness::start();
    media::start();
    bluetooth::start();
    notifications::start();
    toast::start();
    tray::start();
    trash::start();
}
