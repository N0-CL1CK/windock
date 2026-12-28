//! Leva os ícones da pasta `icons` e os do projeto para os atalhos do usuário, a Lixeira, as pastas
//! e os discos.

pub mod all_folders;
mod builtin;
pub mod custom;
mod folders;
mod ico;
mod originals;

use crate::{
    config,
    platform::{
        appearance, shell,
        shell_icons::{self, Hive, Location},
        trash,
    },
};
use originals::Originals;
use std::{
    collections::{BTreeMap, HashMap},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

/// Junta rajadas de avisos, como as de um instalador.
const DELAY: Duration = Duration::from_millis(700);

const PLACES: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\CLSID";
const TRASH: &str = "{645FF040-5081-101B-9F08-00AA002F954E}";
const COMPUTER: &str = "{20D04FE0-3AEA-1069-A2D8-08002B30309D}";

/// Pastas do usuário que o Windows mostra em Este Computador, e o nome da imagem de cada uma.
const FOLDERS: [(&str, &str); 7] = [
    ("{B4BFCC3A-DB2C-424C-B029-7FE99A87C641}", "Área de Trabalho"),
    ("{d3162b92-9365-467a-956b-92703aca08af}", "Documentos"),
    ("{088e3905-0323-4b02-9826-5d99428e115f}", "Downloads"),
    ("{24ad3ad4-a569-4530-98e1-ab02f9417aa8}", "Imagens"),
    ("{3dfdf296-dbec-4fb4-81d1-6a3438bcf4de}", "Músicas"),
    ("{f86fa3ab-70d2-4fc7-9c99-fcbf05467f3a}", "Vídeos"),
    ("{0DB7E03F-FC29-4DC6-9020-FF41B59E513A}", "Objetos 3D"),
];

enum Event {
    Enabled(bool),
    Changed,
}

static WORKER: OnceLock<Sender<Event>> = OnceLock::new();

/// Liga ou desliga a troca. Desligar devolve os ícones originais. Volta na hora.
pub fn set_enabled(enabled: bool) {
    let worker = WORKER.get_or_init(|| spawn(Target::user));
    let _ = worker.send(Event::Enabled(enabled));
}

/// Os ícones do usuário ou o tema mudaram.
pub fn refresh() {
    if let Some(worker) = WORKER.get() {
        let _ = worker.send(Event::Changed);
    }
}

fn spawn(target: impl FnOnce() -> Target + Send + 'static) -> Sender<Event> {
    let (sender, receiver) = channel();
    let events = sender.clone();
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        work(target(), events, receiver);
    });
    sender
}

fn work(mut target: Target, events: Sender<Event>, receiver: Receiver<Event>) {
    let (mut enabled, mut watching) = (false, false);
    while let Ok(first) = receiver.recv() {
        std::thread::sleep(DELAY);
        for event in std::iter::once(first).chain(receiver.try_iter()) {
            if let Event::Enabled(value) = event {
                enabled = value;
            }
        }
        if enabled && !watching {
            watching = true;
            for (folder, deep) in target.folders.clone() {
                let events = events.clone();
                config::watch(folder, deep, move || drop(events.send(Event::Changed)));
            }
        }
        target.dark = appearance::state().dark;
        if let Err(error) = target.update(enabled) {
            eprintln!("ícones do Windows não atualizados: {error}");
        }
    }
}

/// Onde procurar e o que mudar. Os testes usam cópias.
struct Target {
    /// Pastas com atalhos, e se as subpastas contam.
    folders: Vec<(PathBuf, bool)>,
    /// Letras dos discos.
    drives: Vec<char>,
    /// Chave do registro com a Lixeira e Este Computador.
    places: String,
    /// Chave do registro com as pastas do usuário e os discos.
    classes: String,
    /// Imagens do usuário.
    images: PathBuf,
    /// Os `.ico` gerados e o que havia antes.
    store: PathBuf,
    dark: bool,
    trash_full: fn() -> bool,
    /// Todas as pastas comuns já usam o ícone do computador.
    all_folders: fn() -> bool,
}

impl Target {
    fn user() -> Self {
        let folders = [(shell_icons::desktop(), false), (shell_icons::start_menu(), true)];
        Self {
            folders: folders.into_iter().filter_map(|(path, deep)| Some((path?, deep))).collect(),
            drives: shell_icons::drives(),
            places: PLACES.into(),
            classes: "Software\\Classes".into(),
            images: config::icons_folder(),
            store: config::folder().join("windows-icons"),
            dark: true,
            trash_full: trash::read,
            all_folders: all_folders::enabled,
        }
    }

    /// Deixa tudo como deve ser. Repetir sem que nada tenha mudado não grava nada: cada gravação
    /// em um atalho gera um novo aviso, e viraria um ciclo.
    fn update(&self, enabled: bool) -> Result<(), String> {
        let mut originals = Originals::load(&self.store)?;
        if !enabled && originals.is_empty() {
            return Ok(());
        }
        std::fs::create_dir_all(&self.store).map_err(|error| error.to_string())?;
        let mut images = Images::new(self, enabled);
        self.update_shortcuts(&mut images, &mut originals)?;
        self.update_places(&mut images, &mut originals)?;
        self.undo_folders(enabled, &mut originals)
    }

    /// O ícone foi posto por nós.
    fn is_ours(&self, icon: &str) -> bool {
        icon.to_lowercase().starts_with(&self.store.to_string_lossy().to_lowercase())
    }

    // --- Atalhos ---

    fn update_shortcuts(&self, images: &mut Images, originals: &mut Originals) -> Result<(), String> {
        let before = originals.clone();
        let mut paths = Vec::new();
        if images.enabled {
            self.folders.iter().for_each(|(folder, deep)| find_shortcuts(folder, *deep, &mut paths));
        }
        paths.extend(originals.shortcuts.keys().map(PathBuf::from));
        paths.sort();
        paths.dedup();

        let mut changes: Vec<(String, Location)> = Vec::new();
        for path in paths {
            let Some(key) = path.to_str().map(str::to_owned) else { continue };
            let known = originals.shortcuts.get(&key);
            let Ok(shortcut) = shell_icons::shortcut(&path) else {
                // Apagado, ou estragado por uma gravação interrompida.
                if known.is_some_and(|known| !path.exists() || self.copy_back(&path, known)) {
                    self.forget(originals, &key);
                }
                continue;
            };
            let ours = self.is_ours(&shortcut.icon.0);
            match images.find(&names(&path, &shortcut)) {
                Some(icon) => {
                    // Um ícone que não é nosso foi posto por um instalador ou pelo usuário, e
                    // passa a ser o original.
                    if known.is_none() || !ours {
                        let original = self.keep(&path, &shortcut.icon, ours)?;
                        originals.shortcuts.insert(key.clone(), original);
                    }
                    if !same(&shortcut.icon, &icon) {
                        changes.push((key, (icon, 0)));
                    }
                }
                None => {
                    if let Some(known) = known
                        && (!ours || self.restore(&path, known))
                    {
                        self.forget(originals, &key);
                    }
                }
            }
        }

        if *originals != before {
            originals.save(&self.store)?;
        }
        if changes.is_empty() {
            return Ok(());
        }
        for (key, icon) in changes {
            let path = Path::new(&key);
            if let Err(error) = shell_icons::set_shortcut_icon(path, &icon) {
                eprintln!("atalho não alterado: {key}: {error}");
                continue;
            }
            shell_icons::item_changed(path);
            if let Some(original) = originals.shortcuts.get_mut(&key) {
                original.written = modified(path);
            }
        }
        originals.save(&self.store)
    }

    fn copies(&self) -> PathBuf {
        self.store.join("originals")
    }

    /// Guarda o atalho como está. Um que já veio com ícone nosso é cópia de outro: o original dele
    /// não é conhecido, e ao desfazer vale o ícone do programa.
    fn keep(&self, path: &Path, icon: &Location, ours: bool) -> Result<originals::Shortcut, String> {
        if ours {
            return Ok(originals::Shortcut::default());
        }
        let copy = format!("{:016x}.lnk", hash(path.to_string_lossy().as_bytes()));
        std::fs::create_dir_all(self.copies())
            .and_then(|()| std::fs::copy(path, self.copies().join(&copy)))
            .map_err(|error| format!("cópia de {}: {error}", path.display()))?;
        Ok(originals::Shortcut { icon: icon.0.clone(), index: icon.1, copy, written: 0 })
    }

    fn restore(&self, path: &Path, original: &originals::Shortcut) -> bool {
        // Se o atalho mudou depois da troca, só o ícone volta.
        if original.written != 0 && original.written == modified(path) && self.copy_back(path, original) {
            return true;
        }
        let result = shell_icons::set_shortcut_icon(path, &(original.icon.clone(), original.index));
        if let Err(error) = &result {
            eprintln!("atalho não restaurado: {}: {error}", path.display());
        }
        shell_icons::item_changed(path);
        result.is_ok()
    }

    fn copy_back(&self, path: &Path, original: &originals::Shortcut) -> bool {
        if original.copy.is_empty() {
            return false;
        }
        let copied = std::fs::read(self.copies().join(&original.copy))
            .and_then(|content| std::fs::write(path, content))
            .is_ok();
        shell_icons::item_changed(path);
        copied
    }

    fn forget(&self, originals: &mut Originals, key: &str) {
        if let Some(original) = originals.shortcuts.remove(key)
            && !original.copy.is_empty()
        {
            let _ = std::fs::remove_file(self.copies().join(original.copy));
        }
    }

    // --- Lixeira, pastas do Windows e discos ---

    fn update_places(&self, images: &mut Images, originals: &mut Originals) -> Result<(), String> {
        let mut changed = false;
        let mut update = |place| self.update_place(place, originals).map(|now| changed |= now);

        let desktop = |id: &str| format!("{}\\{id}\\DefaultIcon", self.places);
        let icons =
            vec![("empty", images.find(&["Lixeira"])), ("full", images.find(&["Lixeira cheia", "Lixeira"]))];
        update(Place { id: TRASH.into(), key: desktop(TRASH), icons, shared: true })?;
        let icons = vec![("", images.own("Este Computador"))];
        update(Place { id: COMPUTER.into(), key: desktop(COMPUTER), icons, shared: true })?;

        for (id, name) in FOLDERS {
            let key = format!("{}\\CLSID\\{id}\\DefaultIcon", self.classes);
            update(Place { id: id.into(), key, icons: vec![("", images.own(name))], shared: false })?;
        }

        for letter in 'A'..='Z' {
            let key = format!("{}\\Applications\\Explorer.exe\\Drives\\{letter}\\DefaultIcon", self.classes);
            // Um disco que não está mais aqui volta ao original.
            let icon = self.drives.contains(&letter).then(|| images.own("Disco")).flatten();
            update(Place { id: format!("{letter}:"), key, icons: vec![("", icon)], shared: false })?;
        }
        if changed {
            shell_icons::places_changed();
        }
        Ok(())
    }

    fn update_place(&self, place: Place, originals: &mut Originals) -> Result<bool, String> {
        let Place { id, key, icons, shared } = place;
        // O valor sem nome é o ícone em uso. Na Lixeira, o próprio Windows copia para ele o de
        // cheia ou o de vazia.
        let names = if id == TRASH { &["", "empty", "full"][..] } else { &[""] };
        let current: BTreeMap<String, String> = names
            .iter()
            .filter_map(|&name| Some((name.to_owned(), shell_icons::value(Hive::User, &key, name)?)))
            .collect();
        let ours = current.values().any(|icon| self.is_ours(icon));
        // Um programa pôs o ícone dele, como o Google Drive no próprio disco.
        let taken = !shared && !ours && !current.is_empty();
        let replacing = !taken && icons.iter().any(|(_, icon)| icon.is_some());
        let original = match originals.places.get(&id).cloned() {
            Some(known) if ours => known,
            None if !replacing => return Ok(false),
            // Trocado por outro programa ou pelo usuário: não há o que desfazer.
            Some(_) if !replacing => {
                originals.places.remove(&id);
                return originals.save(&self.store).map(|()| false);
            }
            _ => {
                let mut original = current.clone();
                original.retain(|_, icon| !self.is_ours(icon));
                originals.places.insert(id.clone(), original.clone());
                originals.save(&self.store)?;
                original
            }
        };

        let mut wanted = original;
        for (name, icon) in icons {
            if let Some(icon) = icon {
                wanted.insert(name.to_owned(), format!("{icon},0"));
            }
        }
        if id == TRASH && (wanted.contains_key("empty") || wanted.contains_key("full")) {
            let states = [wanted.get("empty"), wanted.get("full")];
            let in_use = current.get("").filter(|icon| states.contains(&Some(icon)));
            let icon = in_use.or_else(|| states[(self.trash_full)() as usize]).cloned();
            wanted.extend(icon.map(|icon| (String::new(), icon)));
        }

        let mut changed = false;
        for &name in names {
            if current.get(name) != wanted.get(name) {
                let value = wanted.get(name).map(String::as_str);
                shell_icons::set_value(Hive::User, &key, name, value).map_err(|error| error.to_string())?;
                changed = true;
            }
        }
        if !replacing {
            shell_icons::remove_empty_key(Hive::User, &key);
            if let (false, Some((parent, _))) = (shared, key.rsplit_once('\\')) {
                shell_icons::remove_empty_key(Hive::User, parent);
            }
            originals.places.remove(&id);
            originals.save(&self.store)?;
        }
        Ok(changed)
    }
}

/// Um item do Windows cujo ícone fica no registro.
struct Place {
    /// Como aparece no arquivo de originais.
    id: String,
    key: String,
    /// Nome do valor e o ícone novo dele.
    icons: Vec<(&'static str, Option<String>)>,
    /// A chave é do próprio Windows, que põe nela os ícones padrão. Nas outras, um ícone que já
    /// estava lá é de algum programa e fica.
    shared: bool,
}

/// Nomes de imagem aceitos para o atalho, por preferência. Vazio se ele não deve mudar.
fn names(path: &Path, shortcut: &shell_icons::Shortcut) -> Vec<String> {
    let Some(program) = shortcut.program.as_deref().filter(|program| !shell::is_own(program)) else {
        return Vec::new();
    };
    let stem = |path: &Path| path.file_stem().map(|stem| stem.to_string_lossy().into_owned());
    let mut names: Vec<String> = stem(path).into_iter().collect();
    // Com argumentos, o atalho pode ser de outra coisa: um site instalado abre o navegador.
    if !shortcut.has_arguments {
        names.push(shell::display_name(program));
        names.extend(stem(Path::new(program)));
    }
    names
}

fn find_shortcuts(folder: &Path, deep: bool, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            if deep {
                find_shortcuts(&path, deep, found);
            }
        } else if path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("lnk")) {
            found.push(path);
        }
    }
}

fn same(current: &Location, icon: &str) -> bool {
    current.1 == 0 && current.0.to_lowercase() == icon.to_lowercase()
}

fn modified(path: &Path) -> i64 {
    std::fs::metadata(path).map_or(0, |data| data.last_write_time() as i64)
}

/// FNV-1a: precisa dar o mesmo resultado em qualquer versão do programa.
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |hash, &byte| (hash ^ byte as u64).wrapping_mul(0x100000001b3))
}

/// Grava ao lado e troca, para ninguém ler um arquivo pela metade.
fn write(path: &Path, content: &[u8]) -> std::io::Result<()> {
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, content)?;
    std::fs::rename(temporary, path)
}

/// Os `.ico` feitos a partir das imagens do usuário.
struct Images<'a> {
    target: &'a Target,
    /// Desligado, nada é encontrado e tudo volta ao original.
    enabled: bool,
    files: Vec<PathBuf>,
    made: HashMap<PathBuf, Option<String>>,
}

impl<'a> Images<'a> {
    fn new(target: &'a Target, enabled: bool) -> Self {
        let files = if enabled { custom::files(&target.images) } else { Vec::new() };
        Self { target, enabled, files, made: HashMap::new() }
    }

    fn find(&mut self, names: &[impl AsRef<str>]) -> Option<String> {
        let names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
        custom::matches(&self.files, &names, self.target.dark).into_iter().find_map(|image| {
            let make = || {
                let content = std::fs::read(image).ok()?;
                let name = image.file_stem()?.to_string_lossy();
                make(&name, &content, || custom::read(image), &self.target.store)
            };
            self.made.entry(image.clone()).or_insert_with(make).clone()
        })
    }

    /// A imagem do usuário ou, se ele não tiver, o desenho do projeto.
    fn own(&mut self, name: &str) -> Option<String> {
        if let Some(icon) = self.find(&[name]) {
            return Some(icon);
        }
        let content = builtin::png(name).filter(|_| self.enabled)?;
        let make = || make(name, content, || custom::png(content), &self.target.store);
        self.made.entry(PathBuf::from(name)).or_insert_with(make).clone()
    }
}

/// O nome inclui o conteúdo: o Windows guarda os ícones pelo caminho e não veria a mudança em um
/// arquivo de mesmo nome. Os antigos ficam, pois atalhos copiados para outros lugares os usam.
fn make(
    name: &str,
    content: &[u8],
    pixels: impl FnOnce() -> Option<shell::IconPixels>,
    store: &Path,
) -> Option<String> {
    // Vírgulas e `%` têm significado nos lugares em que o caminho é gravado.
    let name: String =
        name.chars().map(|c| if c.is_alphanumeric() || " -_.".contains(c) { c } else { '_' }).collect();
    let path = store.join(format!("{name}-{:016x}.ico", hash(content)));
    if !path.exists() {
        let result = write(&path, &ico::encode(&pixels()?));
        if let Err(error) = result {
            eprintln!("ícone não gerado: {}: {error}", path.display());
            return None;
        }
    }
    path.to_str().map(str::to_owned)
}

#[cfg(test)]
mod tests;
