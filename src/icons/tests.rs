use super::*;
use crate::render::{color, snapshot::Snapshot};
use windows::Win32::{
    Foundation::ERROR_FILE_NOT_FOUND,
    Graphics::Direct2D::Common::D2D_RECT_F,
    System::{Com::*, Registry::*},
    UI::Shell::{IShellLinkW, ShellLink},
};
use windows::core::{HSTRING, Interface};

/// Pastas e chave do registro só do teste, apagadas no fim.
struct Copy {
    root: PathBuf,
    target: Target,
}

impl Copy {
    fn new(name: &str) -> Self {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let root = std::env::temp_dir().join(format!("macos-gui-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for folder in ["atalhos/sub", "icons"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        let target = Target {
            folders: vec![(root.join("atalhos"), true)],
            drives: Vec::new(),
            places: format!("Software\\macos-gui-teste\\{name}"),
            classes: format!("Software\\macos-gui-teste\\{name}\\classes"),
            images: root.join("icons"),
            store: root.join("windows-icons"),
            dark: true,
            trash_full: || false,
            all_folders: || false,
        };
        clear(&target.places);
        Self { root, target }
    }

    fn image(&self, name: &str, red: f32) {
        let snapshot = Snapshot::new(256, 256).unwrap();
        let area = D2D_RECT_F { right: 256.0, bottom: 256.0, ..Default::default() };
        snapshot
            .surface
            .draw(|surface| surface.fill_round(area, 0.0, color(red, 0.0, 1.0 - red, 1.0)))
            .unwrap();
        snapshot.save(&self.root.join("icons").join(name)).unwrap();
    }

    fn link(&self, name: &str, program: &str, arguments: &str, icon: &str) -> PathBuf {
        let path = self.root.join("atalhos").join(name);
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(&HSTRING::from(format!("C:\\Windows\\System32\\{program}"))).unwrap();
            link.SetArguments(&HSTRING::from(arguments)).unwrap();
            if !icon.is_empty() {
                link.SetIconLocation(&HSTRING::from(icon), 3).unwrap();
            }
            link.cast::<IPersistFile>().unwrap().Save(&HSTRING::from(path.as_path()), true).unwrap();
        }
        path
    }

    fn icon(&self, path: &Path) -> String {
        shell_icons::shortcut(path).unwrap().icon.0
    }

    fn trash(&self) -> [Option<String>; 3] {
        let key = format!("{}\\{TRASH}\\DefaultIcon", self.target.places);
        ["", "empty", "full"].map(|name| shell_icons::value(Hive::User, &key, name))
    }

    fn set_trash(&self, name: &str, value: &str) {
        let key = format!("{}\\{TRASH}\\DefaultIcon", self.target.places);
        shell_icons::set_value(Hive::User, &key, name, Some(value)).unwrap();
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        clear(&self.target.places);
        shell_icons::remove_empty_key(Hive::User, "Software\\macos-gui-teste");
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn clear(key: &str) {
    let result = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) };
    assert!(result.is_ok() || result == ERROR_FILE_NOT_FOUND, "{result:?}");
}

#[test]
fn shortcuts_change_and_come_back_whole() {
    let copy = Copy::new("atalhos");
    copy.image("Bloco dark.png", 1.0);
    copy.image("Bloco light.png", 0.0);
    copy.image("notepad.png", 0.5);
    let named = copy.link("Bloco.lnk", "notepad.exe", "", "C:\\Windows\\System32\\shell32.dll");
    let by_program = copy.link("sub/Outro nome.lnk", "notepad.exe", "", "");
    // O programa bate, mas os argumentos dizem que é outra coisa.
    let site = copy.link("Site.lnk", "notepad.exe", "--app-id=1", "");
    let before = [&named, &by_program, &site].map(|path| std::fs::read(path).unwrap());

    copy.target.update(true).unwrap();
    let dark = copy.icon(&named);
    assert!(copy.target.is_ours(&dark) && dark.contains("Bloco dark-"), "{dark}");
    assert!(copy.icon(&by_program).contains("notepad-"));
    assert_eq!(std::fs::read(&site).unwrap(), before[2]);
    // O Windows lê o arquivo gerado.
    let pixels = shell::icon(&dark, 48).unwrap();
    assert_eq!((pixels.width, &pixels.data[..4]), (48, &[0, 0, 255, 255][..]));

    // Repetir não grava nada, ou os avisos virariam um ciclo.
    let dates = [&named, &by_program].map(|path| modified(path));
    copy.target.update(true).unwrap();
    assert_eq!([&named, &by_program].map(|path| modified(path)), dates);

    let light = Target { dark: false, ..copy_of(&copy.target) };
    light.update(true).unwrap();
    assert!(copy.icon(&named).contains("Bloco light-"));

    copy.target.update(false).unwrap();
    assert_eq!([&named, &by_program, &site].map(|path| std::fs::read(path).unwrap()), before);
    assert!(Originals::load(&copy.target.store).unwrap().is_empty());
    assert_eq!(std::fs::read_dir(copy.target.copies()).unwrap().count(), 0);
}

fn copy_of(target: &Target) -> Target {
    Target {
        folders: Vec::new(),
        drives: target.drives.clone(),
        places: target.places.clone(),
        classes: target.classes.clone(),
        images: target.images.clone(),
        store: target.store.clone(),
        dark: target.dark,
        trash_full: target.trash_full,
        all_folders: target.all_folders,
    }
}

#[test]
fn changes_made_by_others_are_respected() {
    let copy = Copy::new("outros");
    copy.image("Bloco.png", 1.0);
    let path = copy.link("Bloco.lnk", "notepad.exe", "", "C:\\a.ico");
    copy.target.update(true).unwrap();
    let ours = copy.icon(&path);

    // Um instalador recria o atalho: a troca é refeita, e o novo passa a ser o original.
    copy.link("Bloco.lnk", "notepad.exe", "", "C:\\b.ico");
    copy.target.update(true).unwrap();
    assert_eq!(copy.icon(&path), ours);

    // Algo mudou no atalho depois da troca: só o ícone volta.
    copy.link("Bloco.lnk", "notepad.exe", "novo", &ours);
    copy.link("Copiado.lnk", "notepad.exe", "", &ours);
    copy.target.update(false).unwrap();
    let shortcut = shell_icons::shortcut(&path).unwrap();
    assert_eq!((shortcut.icon.0.as_str(), shortcut.icon.1, shortcut.has_arguments), ("C:\\b.ico", 3, true));

    // A imagem sumiu: o atalho volta sozinho. Um atalho apagado é esquecido.
    copy.target.update(true).unwrap();
    assert_eq!(copy.icon(&path), ours);
    std::fs::remove_file(copy.root.join("icons/Bloco.png")).unwrap();
    copy.target.update(true).unwrap();
    assert_eq!(copy.icon(&path), "C:\\b.ico");
    copy.image("Bloco.png", 1.0);
    copy.target.update(true).unwrap();
    std::fs::remove_file(&path).unwrap();
    copy.target.update(true).unwrap();
    assert!(Originals::load(&copy.target.store).unwrap().shortcuts.is_empty());
}

#[test]
fn damaged_shortcut_comes_back_from_the_copy() {
    let copy = Copy::new("estragado");
    copy.image("Bloco.png", 1.0);
    let path = copy.link("Bloco.lnk", "notepad.exe", "", "C:\\a.ico");
    let before = std::fs::read(&path).unwrap();
    copy.target.update(true).unwrap();
    std::fs::write(&path, b"pela metade").unwrap();
    copy.target.update(false).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn unreadable_originals_stop_everything() {
    let copy = Copy::new("ilegivel");
    copy.image("Bloco.png", 1.0);
    let path = copy.link("Bloco.lnk", "notepad.exe", "", "C:\\a.ico");
    std::fs::create_dir_all(&copy.target.store).unwrap();
    std::fs::write(copy.target.store.join("originals.toml"), "[").unwrap();
    assert!(copy.target.update(true).is_err());
    assert_eq!(copy.icon(&path), "C:\\a.ico");
}

#[test]
fn trash_follows_its_state_and_comes_back() {
    let copy = Copy::new("lixeira");
    copy.image("Lixeira.png", 0.0);
    copy.image("Lixeira cheia.png", 1.0);
    let original = |icon: &str| Some(format!("%SystemRoot%\\{icon}"));
    for (name, icon) in [("", "vazia"), ("empty", "vazia"), ("full", "cheia")] {
        copy.set_trash(name, &original(icon).unwrap());
    }
    copy.target.update(true).unwrap();
    let [used, empty, full] = copy.trash().map(Option::unwrap);
    assert!(empty.contains("\\Lixeira-") && full.contains("\\Lixeira cheia-") && full.ends_with(".ico,0"));
    assert_eq!(used, empty);

    // O Windows troca o ícone em uso quando a Lixeira enche; isso não é desfeito.
    copy.set_trash("", &full);
    copy.target.update(true).unwrap();
    assert_eq!(copy.trash()[0].as_ref(), Some(&full));

    let filled = Target { trash_full: || true, ..copy_of(&copy.target) };
    filled.update(false).unwrap();
    assert_eq!(copy.trash(), [original("cheia"), original("vazia"), original("cheia")]);
    assert!(Originals::load(&copy.target.store).unwrap().is_empty());
}

#[test]
fn trash_without_values_ends_without_values() {
    let copy = Copy::new("lixeira-sem-valores");
    copy.image("Lixeira.png", 0.0);
    copy.target.update(true).unwrap();
    assert!(copy.trash().iter().all(Option::is_some));
    copy.target.update(false).unwrap();
    assert_eq!(copy.trash(), [None, None, None]);
}

fn drive_key(copy: &Copy, letter: char) -> String {
    format!("{}\\Applications\\Explorer.exe\\Drives\\{letter}\\DefaultIcon", copy.target.classes)
}

#[test]
fn folders_and_drives_change_and_come_back() {
    let mut copy = Copy::new("lugares");
    copy.target.drives = vec!['C', 'G'];
    let folder = format!("{}\\CLSID\\{}\\DefaultIcon", copy.target.classes, FOLDERS[2].0);
    let (first, second) = (drive_key(&copy, 'C'), drive_key(&copy, 'G'));
    let value = |key: &str| shell_icons::value(Hive::User, key, "");
    shell_icons::set_value(Hive::User, &second, "", Some("C:\\google.exe,0")).unwrap();

    copy.target.update(true).unwrap();
    assert!(value(&folder).unwrap().contains("\\Downloads-"));
    assert!(value(&first).unwrap().contains("\\Disco-"));
    // O ícone que um programa pôs no disco dele fica.
    assert_eq!(value(&second).as_deref(), Some("C:\\google.exe,0"));

    // A imagem do usuário vale mais que o desenho do projeto.
    copy.image("Downloads dark.png", 1.0);
    // Um disco retirado volta ao original.
    copy.target.drives = vec!['G'];
    copy.target.update(true).unwrap();
    assert!(value(&folder).unwrap().contains("\\Downloads dark-"));
    assert_eq!(value(&first), None);

    copy.target.update(false).unwrap();
    assert_eq!(value(&folder), None);
    assert_eq!(value(&second).as_deref(), Some("C:\\google.exe,0"));
    assert!(Originals::load(&copy.target.store).unwrap().is_empty());
}

#[test]
fn every_builtin_image_is_readable() {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    for name in FOLDERS.map(|(_, name)| name).into_iter().chain(["Pasta", "Disco", "Este Computador"]) {
        let image = custom::png(builtin::png(name).expect(name)).expect(name);
        assert_eq!(image.width, image.height, "{name}");
        assert!(image.width > 200, "{name}: {}", image.width);
    }
}

fn is_read_only(path: &Path) -> bool {
    std::fs::metadata(path).unwrap().permissions().readonly()
}

#[test]
fn folders_changed_one_by_one_are_undone() {
    let mut copy = Copy::new("pastas");
    let ours = copy.target.store.join("Pasta-1.ico");
    let folder = |name: &str, icon: &str| {
        let path = copy.root.join(name);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("desktop.ini"), format!("[.ShellClassInfo]\r\nIconResource={icon},0\r\n"))
            .unwrap();
        shell_icons::set_hidden(&path.join("desktop.ini"), true).unwrap();
        shell_icons::set_read_only(&path, true).unwrap();
        path
    };
    let plain = folder("Comum", ours.to_str().unwrap());
    let marked = folder("Marcada", ours.to_str().unwrap());
    let custom = folder("Com ícone", "C:\\a.ico");
    let gone = copy.root.join("Apagada");
    let mut originals = Originals::default();
    for (path, read_only) in [(&plain, false), (&marked, true), (&custom, false), (&gone, false)] {
        originals.folders.insert(path.to_str().unwrap().into(), read_only);
    }
    std::fs::create_dir_all(&copy.target.store).unwrap();
    originals.save(&copy.target.store).unwrap();

    // Antes da troca de todas, as pastas mantêm o ícone.
    copy.target.update(true).unwrap();
    assert!(plain.join("desktop.ini").exists());

    copy.target.all_folders = || true;
    copy.target.update(true).unwrap();
    assert!(!plain.join("desktop.ini").exists() && !is_read_only(&plain));
    assert!(!marked.join("desktop.ini").exists() && is_read_only(&marked));
    assert!(custom.join("desktop.ini").exists() && is_read_only(&custom));
    assert!(Originals::load(&copy.target.store).unwrap().folders.is_empty());
    // Somente leitura, as pastas não seriam apagadas no fim.
    copy.target.update(false).unwrap();
    for path in [&marked, &custom] {
        shell_icons::set_read_only(path, false).unwrap();
    }
}

/// O serviço inteiro: ligar, perceber um atalho novo e desligar.
#[test]
fn new_shortcut_is_noticed() {
    let copy = Copy::new("servico");
    copy.image("Bloco.png", 1.0);
    let first = copy.link("Bloco.lnk", "notepad.exe", "", "C:\\a.ico");
    let target = Target { folders: copy.target.folders.clone(), ..copy_of(&copy.target) };
    let wait = |path: &Path, ours: bool| {
        let changed = (0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            shell_icons::shortcut(path).is_ok_and(|link| copy.target.is_ours(&link.icon.0) == ours)
        });
        assert!(changed, "{}", path.display());
    };
    let worker = spawn(move || target);
    worker.send(Event::Enabled(true)).unwrap();
    wait(&first, true);
    let second = copy.link("sub/Bloco.lnk", "notepad.exe", "", "C:\\b.ico");
    wait(&second, true);
    worker.send(Event::Enabled(false)).unwrap();
    wait(&second, false);
    wait(&first, false);
    assert_eq!((copy.icon(&first), copy.icon(&second)), ("C:\\a.ico".into(), "C:\\b.ico".into()));
}

/// Só lê: mostra o que mudaria neste computador.
/// `cargo test -- --ignored --nocapture real_shortcuts`
#[test]
#[ignore]
fn real_shortcuts() {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let target = Target::user();
    let files = custom::files(&target.images);
    let mut paths = Vec::new();
    target.folders.iter().for_each(|(folder, deep)| find_shortcuts(folder, *deep, &mut paths));
    let started = std::time::Instant::now();
    for path in &paths {
        let Ok(shortcut) = shell_icons::shortcut(path) else {
            println!("ilegível: {}", path.display());
            continue;
        };
        let names = names(path, &shortcut);
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        if let Some(image) = custom::matches(&files, &names, true).first() {
            println!("{} <- {}", path.display(), image.display());
        }
    }
    println!("{} atalhos em {:?}", paths.len(), started.elapsed());
}

/// Aplica e desfaz em cópias dos atalhos deste computador, com as imagens reais. Deixa os `.ico`
/// em `target/snapshots/windows-icons`.
/// `cargo test -- --ignored --nocapture real_copies`
#[test]
#[ignore]
fn real_copies() {
    let mut copy = Copy::new("reais");
    copy.target.images = config::icons_folder();
    let mut paths = Vec::new();
    Target::user().folders.iter().for_each(|(folder, deep)| find_shortcuts(folder, *deep, &mut paths));
    let copies: Vec<PathBuf> = (0..paths.len())
        .map(|i| copy.root.join(format!("atalhos/{i}")).join(paths[i].file_name().unwrap()))
        .collect();
    for (from, to) in paths.iter().zip(&copies) {
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(from, to).unwrap();
    }
    let contents = || copies.iter().map(|path| std::fs::read(path).unwrap()).collect::<Vec<_>>();
    let programs =
        || copies.iter().map(|path| shell_icons::shortcut(path).unwrap().program).collect::<Vec<_>>();
    let (before, opened) = (contents(), programs());
    let started = std::time::Instant::now();
    copy.target.update(true).unwrap();
    println!("primeira vez: {:?}", started.elapsed());
    let changed = contents().iter().zip(&before).filter(|(now, before)| now != before).count();
    println!("{changed} de {} atalhos mudaram", copies.len());
    assert_eq!(programs(), opened);
    let started = std::time::Instant::now();
    let after = contents();
    copy.target.update(true).unwrap();
    println!("sem mudanças: {:?}", started.elapsed());
    assert!(contents() == after);
    let folder = Path::new("target/snapshots/windows-icons");
    std::fs::create_dir_all(folder).unwrap();
    for file in custom::files(&copy.target.store).iter().filter(|f| f.extension().is_some_and(|e| e == "ico"))
    {
        std::fs::copy(file, folder.join(file.file_name().unwrap())).unwrap();
    }
    copy.target.update(false).unwrap();
    assert!(contents() == before);
}
