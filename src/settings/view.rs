//! Conteúdo da janela de configurações.

use super::CHANGED;
use crate::{
    config::{self, AppearanceConfig, Config},
    icons::all_folders,
    platform::autostart,
    render::{font_available, set_font},
    ui::{Align, Rect, Style, TITLE_BAR, Ui, View, color},
};
use std::{
    process::Command,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::PostQuitMessage};

pub const WIDTH: f32 = 440.0;
/// Altura da aba mais alta, a da dock.
pub const MAX_HEIGHT: f32 = 538.0;

const APPLE_FONT: &str = "SF Pro";
const MARGIN: f32 = 16.0;
const ROW: f32 = 42.0;
const GAP: f32 = 12.0;
/// Espera antes de gravar: durante um arraste, só as pausas são aplicadas. Mudar o tamanho da dock
/// a cada passo faria as janelas maximizadas piscarem.
const SAVE_DELAY: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tab {
    Dock,
    Bar,
    General,
}

const TABS: [Tab; 3] = [Tab::Dock, Tab::Bar, Tab::General];

pub struct Settings {
    tab: Tab,
    config: Config,
    /// Como está no arquivo.
    saved: Config,
    /// O arquivo existe, mas não pode ser lido.
    broken: Option<String>,
    /// Última falha ao gravar.
    error: Option<String>,
    changed_at: Option<Instant>,
    autostart: bool,
    /// Todas as pastas usam o ícone próprio.
    all_folders: bool,
    confirming_reset: bool,
    /// A fonte da Apple está disponível neste computador.
    apple_font: bool,
}

impl Settings {
    pub fn open() -> Self {
        let mut settings = Self::new(Config::default(), autostart::enabled());
        settings.apple_font = font_available(APPLE_FONT);
        settings.all_folders = all_folders::enabled();
        settings.reload();
        settings
    }

    fn new(config: Config, autostart: bool) -> Self {
        Self {
            tab: Tab::Dock,
            saved: config.clone(),
            config,
            broken: None,
            error: None,
            changed_at: None,
            autostart,
            all_folders: false,
            confirming_reset: false,
            apple_font: false,
        }
    }

    fn reload(&mut self) {
        match Config::load() {
            Ok(config) => {
                self.broken = None;
                (self.saved, self.config) = (config.clone(), config);
            }
            Err(error) => self.broken = Some(error),
        }
    }

    fn save(&mut self) {
        self.changed_at = None;
        match self.config.save(&self.saved) {
            Ok(()) => {
                self.saved = self.config.clone();
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }

    /// Desenha e altera só os valores em memória, para os testes poderem clicar.
    fn draw(&mut self, ui: &mut Ui<'_>) -> Option<Request> {
        if let Some(error) = &self.broken {
            return broken(ui, error);
        }
        let names = ["Dock", "Barra superior", "Geral"];
        let selected = TABS.iter().position(|&tab| tab == self.tab).unwrap_or(0);
        let area = Rect::new(MARGIN, TITLE_BAR + 2.0, WIDTH - 2.0 * MARGIN, 28.0);
        if let Some(index) = ui.tabs(area, &names, selected) {
            self.tab = TABS[index];
            self.confirming_reset = false;
        }
        let mut form = Form { ui, y: area.bottom() + GAP, left: 0 };
        let mut request = None;
        match self.tab {
            Tab::Dock => dock(&mut form, &mut self.config),
            Tab::Bar => bar(&mut form, &mut self.config),
            Tab::General => {
                form.card(4 + self.apple_font as usize);
                let mut enabled = self.autostart;
                form.switch("Abrir junto com o Windows", "", &mut enabled, true);
                if enabled != self.autostart {
                    request = Some(Request::Autostart(enabled));
                }
                if self.apple_font {
                    let font = &mut self.config.appearance.font;
                    let mut apple = font == APPLE_FONT;
                    form.switch("Usar a fonte San Francisco", "", &mut apple, true);
                    // Outra fonte escolhida no arquivo só sai com um clique.
                    if apple != (font == APPLE_FONT) {
                        *font = if apple { APPLE_FONT.into() } else { AppearanceConfig::default().font };
                    }
                }
                let hint = "Atalhos, discos, Downloads, Lixeira...; desligar desfaz";
                let icons = &mut self.config.appearance.windows_icons;
                form.switch("Usar meus ícones no Windows", hint, icons, true);
                let mut folders = self.all_folders;
                let hint = "Pede administrador e fecha as janelas do Explorador";
                form.switch("Trocar o ícone de todas as pastas", hint, &mut folders, true);
                if folders != self.all_folders {
                    request = Some(Request::AllFolders(folders));
                }
                if form.reset(&mut self.confirming_reset) {
                    self.config = Config::default();
                }
            }
        }
        let mut y = form.y;
        if let Some(error) = &self.error {
            let style = Style { color: color(1.0, 0.35, 0.3, 1.0), ..ui.style(12.0) };
            ui.text(
                Rect::new(MARGIN, y, WIDTH - 2.0 * MARGIN, 20.0),
                &format!("Não foi salvo: {error}"),
                style,
            );
            y += 20.0 + GAP;
        }
        ui.set_height(y + MARGIN - GAP);
        request
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Request {
    Autostart(bool),
    AllFolders(bool),
    OpenFile,
    StartOver,
}

impl View for Settings {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        // Uma mudança ainda não gravada vale mais que o arquivo.
        if self.changed_at.is_none() && CHANGED.swap(false, Ordering::Relaxed) {
            self.reload();
        }
        let before = self.config.clone();
        match self.draw(ui) {
            Some(Request::Autostart(enabled)) => {
                self.error = autostart::set(enabled).err();
                self.autostart = autostart::enabled();
            }
            Some(Request::AllFolders(on)) => {
                self.error = all_folders::set(on).err();
                self.all_folders = all_folders::enabled();
            }
            Some(Request::OpenFile) => drop(Command::new("notepad.exe").arg(config::path()).spawn()),
            Some(Request::StartOver) => match config::set_aside() {
                Ok(()) => self.reload(),
                Err(error) => self.broken = Some(error.to_string()),
            },
            None => {}
        }
        set_font(&self.config.appearance.font);
        if self.config != before {
            self.changed_at = Some(Instant::now());
        }
        if let Some(changed) = self.changed_at {
            match SAVE_DELAY.checked_sub(changed.elapsed()) {
                Some(rest) if !rest.is_zero() => ui.wake_in(rest),
                _ => self.save(),
            }
        }
    }

    fn closed(&mut self, _hwnd: HWND) {
        if self.changed_at.is_some() {
            self.save();
        }
        unsafe { PostQuitMessage(0) }
    }
}

fn dock(form: &mut Form<'_, '_>, config: &mut Config) {
    let dock = &mut config.dock;
    let pixels = |value: f32| format!("{value:.0} px");
    form.card(4);
    form.slider("Tamanho dos ícones", &mut dock.icon_size, (24.0, 128.0, 2.0), pixels, true);
    form.switch("Ampliar ao passar o mouse", "", &mut dock.magnification, true);
    dock.magnified_size = dock.magnified_size.max(dock.icon_size);
    let range = (dock.icon_size, 200.0, 2.0);
    form.slider("Tamanho ampliado", &mut dock.magnified_size, range, pixels, dock.magnification);
    form.switch("Mostrar o nome dos apps", "", &mut dock.show_labels, true);
    form.card(3);
    form.slider("Opacidade do fundo", &mut dock.opacity, (0.0, 1.0, 0.05), percent, true);
    form.slider("Distância da borda", &mut dock.bottom_margin, (0.0, 64.0, 1.0), pixels, true);
    form.switch("Efeito lâmpada ao minimizar", "", &mut dock.minimize_effect, true);
    form.card(3);
    let hint = "Encoste o mouse na borda de baixo para ela voltar";
    form.switch("Ocultar automaticamente", hint, &mut dock.auto_hide, true);
    let hint = "Janelas maximizadas terminam acima da dock";
    form.switch("Reservar espaço", hint, &mut dock.reserve_space, !dock.auto_hide);
    form.switch("Esconder a barra do Windows", "", &mut dock.replace_taskbar, true);
}

fn bar(form: &mut Form<'_, '_>, config: &mut Config) {
    let bar = &mut config.bar;
    form.card(5);
    form.switch("Mostrar a barra superior", "", &mut bar.enabled, true);
    form.slider("Opacidade do fundo", &mut bar.opacity, (0.0, 1.0, 0.05), percent, bar.enabled);
    form.switch("Mostrar a data", "", &mut bar.show_date, bar.enabled);
    form.switch("Mostrar os segundos", "", &mut bar.show_seconds, bar.enabled);
    form.switch("Ilha dinâmica", "Música, notificações e volume", &mut bar.island, bar.enabled);
}

fn percent(value: f32) -> String {
    format!("{:.0}%", value * 100.0)
}

fn broken(ui: &mut Ui<'_>, error: &str) -> Option<Request> {
    let width = WIDTH - 2.0 * MARGIN;
    let title = Style { weight: 600, ..ui.style(14.0) };
    ui.text(Rect::new(MARGIN, TITLE_BAR + 6.0, width, 22.0), "O arquivo de configuração tem um erro", title);
    let style = Style { color: ui.theme.text_dim, wrap: true, ..ui.style(12.0) };
    ui.text(Rect::new(MARGIN, TITLE_BAR + 32.0, width, 80.0), error, style);
    let y = TITLE_BAR + 120.0;
    let mut request = None;
    if ui.button(Rect::new(MARGIN, y, 130.0, 28.0), "Abrir o arquivo") {
        request = Some(Request::OpenFile);
    }
    // O arquivo com erro é guardado com outro nome.
    if ui.button(Rect::new(MARGIN + 142.0, y, 150.0, 28.0), "Começar do zero") {
        request = Some(Request::StartOver);
    }
    ui.set_height(y + 28.0 + MARGIN);
    request
}

/// Linhas de opções, de cima para baixo.
struct Form<'a, 'b> {
    ui: &'a mut Ui<'b>,
    y: f32,
    /// Linhas que faltam no cartão atual.
    left: usize,
}

impl Form<'_, '_> {
    /// Fundo das próximas `rows` linhas. Os cartões têm um espaço entre si.
    fn card(&mut self, rows: usize) {
        let area = Rect::new(MARGIN, self.y, WIDTH - 2.0 * MARGIN, ROW * rows as f32);
        self.ui.fill(area, 8.0, self.ui.theme.card);
        for row in 1..rows {
            self.ui.separator(area.x + 14.0, area.y + ROW * row as f32, area.w - 28.0);
        }
        self.left = rows;
    }

    /// Avança para a próxima linha e escreve o nome dela.
    fn row(&mut self, text: &str, hint: &str, enabled: bool) -> Rect {
        let area = Rect::new(MARGIN, self.y, WIDTH - 2.0 * MARGIN, ROW);
        self.y += ROW;
        self.left -= 1;
        if self.left == 0 {
            self.y += GAP;
        }
        let theme = self.ui.theme;
        let style = Style { color: if enabled { theme.text } else { theme.text_dim }, ..self.ui.style(13.0) };
        let label = Rect::new(area.x + 14.0, area.y, area.w - 80.0, area.h);
        if hint.is_empty() {
            self.ui.text(label, text, style);
        } else {
            self.ui.text(Rect { y: area.y + 4.0, h: 19.0, ..label }, text, style);
            let style = Style { color: theme.text_dim, ..self.ui.style(11.0) };
            self.ui.text(Rect { y: area.y + 21.0, h: 16.0, ..label }, hint, style);
        }
        area
    }

    /// O clique vale na linha inteira.
    fn switch(&mut self, text: &str, hint: &str, on: &mut bool, enabled: bool) {
        let area = self.row(text, hint, enabled);
        if enabled && self.ui.clicked(area) {
            *on = !*on;
        }
        self.ui.switch(Rect::new(area.right() - 50.0, area.y + 11.0, 36.0, 20.0), *on, enabled);
    }

    /// `range`: mínimo, máximo e passo.
    fn slider(
        &mut self,
        text: &str,
        value: &mut f32,
        (min, max, step): (f32, f32, f32),
        show: impl Fn(f32) -> String,
        enabled: bool,
    ) {
        let area = self.row(text, "", enabled);
        let track = Rect::new(area.x + 170.0, area.y + 13.0, 170.0, 16.0);
        if let Some(position) = self.ui.track(track, (*value - min) / (max - min), enabled) {
            *value = (((min + position * (max - min)) / step).round() * step).clamp(min, max);
        }
        let dim = self.ui.theme.text_dim;
        let style = Style { align: Align::Right, color: dim, ..self.ui.style(12.0) };
        self.ui.text(Rect::new(area.right() - 64.0, area.y, 50.0, area.h), &show(*value), style);
    }

    /// Botão que pede confirmação. O de confirmar fica em outro lugar, para um clique duplo não
    /// apagar as escolhas.
    fn reset(&mut self, confirming: &mut bool) -> bool {
        // Com os dois botões, o texto comprido não cabe.
        let hint = if *confirming { "Tem certeza?" } else { "Desfaz as mudanças da dock e da barra" };
        let area = self.row("Restaurar padrões", hint, true);
        let button = |right: f32| Rect::new(area.right() - right, area.y + 8.0, 92.0, 26.0);
        if !*confirming {
            *confirming = self.ui.button(button(106.0), "Restaurar...");
            return false;
        }
        let confirmed = self.ui.button(button(206.0), "Restaurar");
        if confirmed || self.ui.button(button(106.0), "Cancelar") {
            *confirming = false;
        }
        confirmed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Input, snapshot};

    /// Não grava nada.
    struct Recorder(Settings, Vec<Request>);

    impl View for Recorder {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.1.extend(self.0.draw(ui));
        }
    }

    fn click(x: f32, y: f32) -> Input {
        Input { cursor: Some((x, y)), press: Some((x, y)), released: true, ..Default::default() }
    }

    /// Grava `target/snapshots/ajustes-*.png` para conferência visual.
    #[test]
    fn screens() {
        let folder = std::path::Path::new("target/snapshots");
        std::fs::create_dir_all(folder).unwrap();
        for (theme, dark) in [("dark", true), ("light", false)] {
            let shot = |view: &mut Recorder, height: f32, events: &[Input], name: &str| {
                let path = folder.join(format!("ajustes-{name}-{theme}.png"));
                assert_eq!(snapshot(view, (WIDTH, height), dark, events, &path), height, "{name}");
            };
            let mut view = Recorder(Settings::new(Config::default(), true), Vec::new());
            // Fim do primeiro controle: 128 px. O tamanho ampliado acompanha.
            let first = TITLE_BAR + 30.0 + GAP;
            let auto_hide = first + 7.0 * ROW + 2.0 * GAP + 20.0;
            let events = [click(355.0, first + 20.0), click(60.0, auto_hide)];
            shot(&mut view, MAX_HEIGHT, &events, "dock");
            let dock = &view.0.config.dock;
            assert_eq!((dock.icon_size, dock.magnified_size, dock.auto_hide), (128.0, 128.0, true));
            // Com a ocultação ligada, reservar espaço não tem efeito e não responde.
            shot(&mut view, MAX_HEIGHT, &[click(60.0, auto_hide + ROW)], "dock");
            assert!(view.0.config.dock.reserve_space);

            let bar = first + 5.0 * ROW + MARGIN;
            view.0.tab = Tab::Bar;
            shot(&mut view, bar, &[click(60.0, first + 3.5 * ROW)], "barra");
            assert!(view.0.config.bar.show_seconds);

            // Restaurar só vale depois de confirmar, e o clique duplo cancela.
            // A linha da fonte só existe se ela estiver no computador.
            view.0.apple_font = true;
            view.0.tab = Tab::General;
            view.0.config.appearance.font = "Outra".into();
            let height = first + 5.0 * ROW + MARGIN;
            shot(&mut view, height, &[Input::default()], "geral-fonte");
            assert_eq!(view.0.config.appearance.font, "Outra");
            shot(&mut view, height, &[click(60.0, first + 1.5 * ROW)], "geral-fonte");
            assert_eq!(view.0.config.appearance.font, APPLE_FONT);
            view.0.apple_font = false;

            let general = first + 4.0 * ROW + MARGIN;
            let button = click(370.0, first + 3.5 * ROW);
            view.0.tab = Tab::General;
            shot(&mut view, general, &[click(60.0, first + 1.5 * ROW)], "geral");
            assert!(view.0.config.appearance.windows_icons);
            shot(&mut view, general, &[click(60.0, first + 2.5 * ROW)], "geral");
            shot(&mut view, general, &[button, button], "geral");
            assert!(!view.0.confirming_reset && view.0.config != Config::default());
            shot(&mut view, general, &[button], "geral-confirmar");
            shot(&mut view, general, &[click(270.0, first + 3.5 * ROW), click(60.0, first + 20.0)], "geral");
            assert_eq!(view.0.config, Config::default());
            assert_eq!(view.1, [Request::AllFolders(true), Request::Autostart(false)]);

            view.0.broken = Some("TOML parse error at line 2, column 9\ninvalid string".into());
            let height = TITLE_BAR + 148.0 + MARGIN;
            shot(&mut view, height, &[click(80.0, TITLE_BAR + 130.0)], "erro");
            assert_eq!(view.1.last(), Some(&Request::OpenFile));
        }
    }
}
