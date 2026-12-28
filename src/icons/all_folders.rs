//! O ícone de todas as pastas comuns de uma vez. O Windows só o lê do registro do computador, que
//! exige administrador e vale para todas as contas.

use super::{Images, Target};
use crate::platform::{
    appearance, explorer,
    shell_icons::{self, Hive},
};
use std::path::{Path, PathBuf};

/// Grava ou desfaz a troca. É o que roda como administrador, e não faz mais nada.
pub const MACHINE_ARGUMENT: &str = "--folder-icons-machine";
/// Faz o Explorador mostrar a troca. Um processo à parte: se ele parasse no meio, a tela ficaria sem
/// o Explorador, e a janela de configurações pode ser fechada a qualquer momento.
pub const REFRESH_ARGUMENT: &str = "--folder-icons-refresh";

const ICONS: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Icons";
/// Pasta aberta e fechada. A fechada é a última: é ela que diz se a troca está feita.
const NAMES: [&str; 2] = ["4", "3"];
const PREVIEWS: &str =
    "Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\Shell\\Bags\\AllFolders\\Shell";
const NO_PREVIEW: &str = "none";
const BACKUP: &str = "Software\\macos-gui";

/// Onde fica a troca. Os testes usam uma chave do usuário.
struct Place {
    hive: Hive,
    icons: String,
    backup: String,
    /// Pasta que todas as contas conseguem ler.
    store: PathBuf,
}

impl Place {
    fn computer() -> Self {
        let data = std::env::var_os("ProgramData").unwrap_or_else(|| "C:\\ProgramData".into());
        Self {
            hive: Hive::Machine,
            icons: ICONS.into(),
            backup: BACKUP.into(),
            store: Path::new(&data).join("macos-gui"),
        }
    }

    fn is_ours(&self, icon: &str) -> bool {
        icon.to_lowercase().starts_with(&format!("{}\\", self.store.display()).to_lowercase())
    }

    fn enabled(&self) -> bool {
        shell_icons::value(self.hive, &self.icons, NAMES[1]).is_some_and(|icon| self.is_ours(&icon))
    }

    fn values(&self) -> [Value<'_>; 2] {
        NAMES.map(|name| Value { hive: self.hive, key: &self.icons, name, backup: &self.backup })
    }

    fn apply(&self, source: &Path) -> Result<(), String> {
        let name = source.file_name().ok_or("ícone inválido")?;
        let icon = self.store.join(name);
        std::fs::create_dir_all(&self.store)
            .and_then(|()| std::fs::copy(source, &icon))
            .map_err(|error| error.to_string())?;
        let text = format!("{},0", icon.display());
        for value in self.values() {
            if let Err(error) = value.replace(&text, |old| self.is_ours(old)) {
                let _ = self.undo();
                return Err(error);
            }
        }
        self.clean(Some(&icon));
        Ok(())
    }

    fn undo(&self) -> Result<(), String> {
        for value in self.values() {
            value.restore(|old| self.is_ours(old))?;
        }
        shell_icons::remove_empty_key(self.hive, &self.icons);
        shell_icons::remove_empty_key(self.hive, &self.backup);
        self.clean(None);
        Ok(())
    }

    /// Apaga os ícones de trocas anteriores.
    fn clean(&self, used: Option<&Path>) {
        for entry in std::fs::read_dir(&self.store).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|extension| extension == "ico") && Some(&*path) != used {
                let _ = std::fs::remove_file(path);
            }
        }
        // Só sai se estiver vazia.
        let _ = std::fs::remove_dir(&self.store);
    }
}

/// Um valor do registro e a chave em que fica o que havia nele. Vazio quer dizer que não existia.
struct Value<'a> {
    hive: Hive,
    key: &'a str,
    name: &'a str,
    backup: &'a str,
}

impl Value<'_> {
    fn replace(&self, new: &str, ours: impl Fn(&str) -> bool) -> Result<(), String> {
        let current = shell_icons::value(self.hive, self.key, self.name);
        if !current.as_deref().is_some_and(ours) {
            self.set(self.backup, Some(current.as_deref().unwrap_or_default()))?;
        }
        self.set(self.key, Some(new))
    }

    fn restore(&self, ours: impl Fn(&str) -> bool) -> Result<(), String> {
        let Some(original) = shell_icons::value(self.hive, self.backup, self.name) else { return Ok(()) };
        // Se outro programa trocou depois, a escolha dele fica.
        if shell_icons::value(self.hive, self.key, self.name).as_deref().is_some_and(ours) {
            self.set(self.key, Some(&*original).filter(|original| !original.is_empty()))?;
        }
        self.set(self.backup, None)
    }

    fn set(&self, key: &str, value: Option<&str>) -> Result<(), String> {
        shell_icons::set_value(self.hive, key, self.name, value).map_err(|error| error.to_string())
    }
}

/// O Windows desenha a prévia do conteúdo com a pasta amarela dele, por cima do ícone.
fn set_previews(key: &str, backup: &str, hidden: bool) -> Result<(), String> {
    let value = Value { hive: Hive::User, key, name: "Logo", backup };
    if hidden {
        return value.replace(NO_PREVIEW, |old| old == NO_PREVIEW && value.saved());
    }
    value.restore(|old| old == NO_PREVIEW)?;
    shell_icons::remove_empty_key(Hive::User, backup);
    Ok(())
}

impl Value<'_> {
    fn saved(&self) -> bool {
        shell_icons::value(self.hive, self.backup, self.name).is_some()
    }
}

pub fn enabled() -> bool {
    Place::computer().enabled()
}

/// Pede a permissão de administrador e espera a resposta. Chame da thread de uma janela em uso: sem
/// ela, o pedido do Windows abre minimizado.
pub fn set(on: bool) -> Result<(), String> {
    let mut icon = String::new();
    if on {
        let target = Target { dark: appearance::state().dark, ..Target::user() };
        std::fs::create_dir_all(&target.store).map_err(|error| error.to_string())?;
        icon = Images::new(&target, true).own("Pasta").ok_or("imagem da pasta ilegível")?;
    }
    explorer::run_as_administrator(&format!("{MACHINE_ARGUMENT} \"{icon}\""))?;
    if enabled() != on {
        return Err("o Windows recusou a troca".into());
    }
    std::env::current_exe()
        .and_then(|exe| std::process::Command::new(exe).arg(REFRESH_ARGUMENT).spawn())
        .map(drop)
        .map_err(|error| error.to_string())
}

/// A parte que roda como administrador. Sem ícone, desfaz.
pub fn run_machine(icon: &str) -> bool {
    let place = Place::computer();
    let result = if icon.is_empty() { place.undo() } else { place.apply(Path::new(icon)) };
    result.is_ok()
}

pub fn run_refresh() {
    if let Err(error) = set_previews(PREVIEWS, BACKUP, enabled()) {
        eprintln!("prévias das pastas não alteradas: {error}");
    }
    if let Err(error) = explorer::clear_thumbnails() {
        eprintln!("miniaturas não apagadas: {error}");
    }
    if let Err(error) = explorer::restart() {
        eprintln!("Explorador não reiniciado: {error}");
        shell_icons::places_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = "Software\\macos-gui-teste";

    fn value(key: &str, name: &str) -> Option<String> {
        shell_icons::value(Hive::User, key, name)
    }

    #[test]
    fn values_change_and_come_back() {
        let root = std::env::temp_dir().join(format!("macos-gui-todas-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let [first, second] = ["Pasta-1.ico", "Pasta-2.ico"].map(|name| root.join(name));
        std::fs::write(&first, "1").unwrap();
        std::fs::write(&second, "2").unwrap();
        let place = Place {
            hive: Hive::User,
            icons: format!("{ROOT}\\todas"),
            backup: format!("{ROOT}\\todas-antes"),
            store: root.join("comum"),
        };
        // Só o da pasta fechada já existia.
        shell_icons::set_value(Hive::User, &place.icons, "3", Some("C:\\a.ico,0")).unwrap();
        assert!(!place.enabled());

        // Trocar de novo não perde o que havia no começo.
        place.apply(&first).unwrap();
        place.apply(&second).unwrap();
        assert!(place.enabled());
        assert!(value(&place.icons, "4").unwrap().ends_with("\\comum\\Pasta-2.ico,0"));
        assert_eq!(std::fs::read_dir(&place.store).unwrap().count(), 1);

        place.undo().unwrap();
        assert!(!place.enabled() && !place.store.exists());
        assert_eq!(value(&place.icons, "3").as_deref(), Some("C:\\a.ico,0"));
        assert_eq!(value(&place.icons, "4"), None);
        // Desfazer sem nada feito não muda nada.
        place.undo().unwrap();
        assert_eq!(value(&place.icons, "3").as_deref(), Some("C:\\a.ico,0"));

        // Trocado por outro programa: fica como ele deixou.
        place.apply(&first).unwrap();
        shell_icons::set_value(Hive::User, &place.icons, "3", Some("C:\\b.ico,0")).unwrap();
        place.undo().unwrap();
        assert_eq!(value(&place.icons, "3").as_deref(), Some("C:\\b.ico,0"));

        shell_icons::set_value(Hive::User, &place.icons, "3", None).unwrap();
        shell_icons::remove_empty_key(Hive::User, &place.icons);
        shell_icons::remove_empty_key(Hive::User, ROOT);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn previews_come_back() {
        let (key, backup) = (format!("{ROOT}\\previas"), format!("{ROOT}\\previas-antes"));
        for original in [None, Some("none"), Some("C:\\a.png")] {
            if original.is_some() {
                shell_icons::set_value(Hive::User, &key, "Logo", original).unwrap();
            }
            set_previews(&key, &backup, true).unwrap();
            set_previews(&key, &backup, true).unwrap();
            assert_eq!(value(&key, "Logo").as_deref(), Some("none"));
            set_previews(&key, &backup, false).unwrap();
            assert_eq!(value(&key, "Logo").as_deref(), original);
            assert_eq!(value(&backup, "Logo"), None);
        }
        shell_icons::set_value(Hive::User, &key, "Logo", None).unwrap();
        shell_icons::remove_empty_key(Hive::User, &key);
        shell_icons::remove_empty_key(Hive::User, ROOT);
    }
}
