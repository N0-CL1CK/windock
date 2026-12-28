//! Leitura e gravação do arquivo de configuração. Quem grava é só a janela de configurações. Campos descritos em `docs/CONFIG.md`.

use serde::{Deserialize, Serialize};
use std::{io::ErrorKind, path::PathBuf};
use toml::{Table, Value};
use windows::Win32::{
    Foundation::WAIT_OBJECT_0,
    Storage::FileSystem::{
        FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
        FindFirstChangeNotificationW, FindNextChangeNotification,
    },
    System::Threading::{INFINITE, WaitForSingleObject},
};
use windows::core::HSTRING;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub dock: DockConfig,
    pub bar: BarConfig,
    pub appearance: AppearanceConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    pub font: String,
    pub windows_icons: bool,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self { font: "Segoe UI".into(), windows_icons: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarConfig {
    pub enabled: bool,
    pub opacity: f32,
    pub show_date: bool,
    pub show_seconds: bool,
    pub island: bool,
}

impl Default for BarConfig {
    fn default() -> Self {
        Self { enabled: true, opacity: 0.7, show_date: true, show_seconds: false, island: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DockConfig {
    pub icon_size: f32,
    pub magnification: bool,
    pub magnified_size: f32,
    pub opacity: f32,
    pub bottom_margin: f32,
    pub show_labels: bool,
    pub auto_hide: bool,
    pub reserve_space: bool,
    pub replace_taskbar: bool,
    pub minimize_effect: bool,
}

impl Default for DockConfig {
    fn default() -> Self {
        Self {
            icon_size: 56.0,
            magnification: true,
            magnified_size: 100.0,
            opacity: 0.5,
            bottom_margin: 6.0,
            show_labels: true,
            auto_hide: false,
            reserve_space: true,
            replace_taskbar: true,
            minimize_effect: true,
        }
    }
}

impl Config {
    fn parse(text: &str) -> Result<Self, toml::de::Error> {
        let mut config: Config = toml::from_str(text)?;
        let dock = &mut config.dock;
        let default = DockConfig::default();
        dock.icon_size = limit(dock.icon_size, 24.0, 128.0, default.icon_size);
        dock.magnified_size = limit(dock.magnified_size, dock.icon_size, 200.0, dock.icon_size);
        dock.opacity = limit(dock.opacity, 0.0, 1.0, default.opacity);
        dock.bottom_margin = limit(dock.bottom_margin, 0.0, 64.0, default.bottom_margin);
        config.bar.opacity = limit(config.bar.opacity, 0.0, 1.0, BarConfig::default().opacity);
        Ok(config)
    }

    /// Lê o arquivo; se ele não existir, usa os padrões.
    pub fn load() -> Result<Self, String> {
        match std::fs::read_to_string(path()) {
            Ok(text) => Self::parse(&text).map_err(|e| e.to_string()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Grava só os campos que mudaram desde `before`. O resto do arquivo é mantido, menos os
    /// comentários.
    pub fn save(&self, before: &Self) -> Result<(), String> {
        let path = path();
        let current = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e.to_string()),
        };
        let text = self.merge(before, &current)?;
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        // Grava ao lado e troca, para a dock nunca ler um arquivo pela metade.
        let temporary = path.with_extension("tmp");
        std::fs::write(&temporary, text).map_err(|e| e.to_string())?;
        std::fs::rename(temporary, path).map_err(|e| e.to_string())
    }

    fn merge(&self, before: &Self, current: &str) -> Result<String, String> {
        let mut file: Table = current.parse().map_err(|e: toml::de::Error| e.to_string())?;
        let (old, new) = (before.fields()?, self.fields()?);
        for (section, name, value) in &new {
            if old.iter().any(|(s, n, v)| (s, n, v) == (section, name, value)) {
                continue;
            }
            match file.entry(section.as_str()).or_insert_with(|| Table::new().into()) {
                Value::Table(table) => drop(table.insert(name.clone(), value.clone())),
                _ => return Err(format!("[{section}] não é uma seção")),
            }
        }
        toml::to_string(&file).map_err(|e| e.to_string())
    }

    /// Seção, nome e valor de cada campo.
    fn fields(&self) -> Result<Vec<(String, String, Value)>, String> {
        let mut fields = Vec::new();
        for (section, values) in Table::try_from(self).map_err(|e| e.to_string())? {
            let Value::Table(values) = values else { continue };
            for (name, value) in values {
                // Sem arredondar, 0.7 seria gravado como 0.699999988079071.
                let value = match value {
                    Value::Float(number) => Value::Float((number * 100.0).round() / 100.0),
                    other => other,
                };
                fields.push((section.clone(), name, value));
            }
        }
        Ok(fields)
    }
}

/// Guarda o arquivo atual com outro nome, para começar de novo sem perdê-lo.
pub fn set_aside() -> std::io::Result<()> {
    std::fs::rename(path(), path().with_extension("antigo.toml"))
}

fn limit(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() { value.clamp(min, max) } else { fallback }
}

pub fn path() -> PathBuf {
    if let Some(path) = std::env::var_os("MACOS_GUI_CONFIG") {
        return path.into();
    }
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("macos-gui").join("config.toml")
}

/// Pasta com fontes usadas só pelo programa.
pub fn fonts_folder() -> PathBuf {
    path().with_file_name("fonts")
}

/// Pasta com os ícones que o usuário escolheu.
pub fn icons_folder() -> PathBuf {
    path().with_file_name("icons")
}

/// Pasta deste arquivo.
pub fn folder() -> PathBuf {
    path().parent().map(PathBuf::from).unwrap_or_default()
}

/// Cria `folder`, se faltar, e chama `changed` quando algo muda nela ou, com `deep`, nas subpastas.
/// A thread fica bloqueada no sistema, sem consumir CPU.
pub fn watch(folder: PathBuf, deep: bool, changed: impl Fn() + Send + 'static) {
    std::thread::spawn(move || unsafe {
        let _ = std::fs::create_dir_all(&folder);
        let filter =
            FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE;
        let Ok(handle) = FindFirstChangeNotificationW(&HSTRING::from(folder.as_path()), deep, filter) else {
            return;
        };
        while WaitForSingleObject(handle, INFINITE) == WAIT_OBJECT_0 {
            changed();
            if FindNextChangeNotification(handle).is_err() {
                return;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_use_defaults() {
        let config = Config::parse("[dock]\nicon_size = 40").unwrap();
        assert_eq!(config.dock.icon_size, 40.0);
        assert_eq!(config.dock.magnified_size, 100.0);
        assert_eq!(Config::parse("").unwrap(), Config::default());
    }

    #[test]
    fn values_are_limited() {
        let text = "[dock]\nicon_size = 128\nmagnified_size = 10\nopacity = nan\nbottom_margin = -3";
        let dock = Config::parse(text).unwrap().dock;
        assert_eq!(dock.magnified_size, 128.0);
        assert_eq!(dock.opacity, 0.5);
        assert_eq!(dock.bottom_margin, 0.0);
    }

    #[test]
    fn only_changed_fields_are_written() {
        let before = Config::parse("[dock]\nopacity = 0.3").unwrap();
        let mut after = before.clone();
        after.dock.auto_hide = true;
        after.bar.opacity = 0.7001;
        after.bar.show_seconds = true;
        let text = after.merge(&before, "outro = 1\n[dock]\nopacity = 0.3\nfuturo = 2").unwrap();
        let expected =
            "outro = 1\n[dock]\nopacity = 0.3\nfuturo = 2\nauto_hide = true\n[bar]\nshow_seconds = true";
        assert_eq!(text.parse::<Table>().unwrap(), expected.parse::<Table>().unwrap());

        after.dock.opacity = 0.7;
        assert!(after.merge(&before, "").unwrap().contains("opacity = 0.7\n"));
        assert!(after.merge(&before, "[dock").is_err());
        assert!(after.merge(&before, "dock = 1").is_err());
    }

    #[test]
    fn invalid_file_is_an_error() {
        assert!(Config::parse("[dock]\nicon_size = \"grande\"").is_err());
    }
}
