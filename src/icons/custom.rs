//! Ícones escolhidos pelo usuário: arquivos com o nome do app na pasta `icons`.

use crate::{
    config,
    platform::shell::{self, IconPixels},
    render,
};
use std::path::{Path, PathBuf};

/// Maior lado lido. Sobra para o recorte da margem.
const MAX_PIXELS: u32 = 320;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Ícone do primeiro nome que tiver um arquivo que possa ser lido. O do tema atual, como em
/// `Brave dark.png`, vem antes do que serve para os dois.
pub fn icon(names: &[&str], dark: bool) -> Option<IconPixels> {
    matches(&files(&config::icons_folder()), names, dark).into_iter().find_map(|path| {
        let icon = read(path);
        if icon.is_none() {
            eprintln!("ícone ignorado: {}", path.display());
        }
        icon
    })
}

pub fn files(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    entries.filter_map(|entry| Some(entry.ok()?.path())).collect()
}

/// Os arquivos que servem para esses nomes, por preferência.
pub fn matches<'a>(files: &'a [PathBuf], names: &[&str], dark: bool) -> Vec<&'a PathBuf> {
    candidates(names, dark).iter().flat_map(|name| matching(files, name)).collect()
}

fn candidates(names: &[&str], dark: bool) -> Vec<String> {
    let theme = if dark { "dark" } else { "light" };
    let names = names.iter().filter(|name| !name.is_empty());
    names.flat_map(|name| [format!("{name} {theme}"), name.to_string()]).collect()
}

fn matching<'a>(files: &'a [PathBuf], name: &str) -> impl Iterator<Item = &'a PathBuf> {
    let name = name.to_lowercase();
    files
        .iter()
        .filter(move |path| path.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase() == name))
}

pub fn read(path: &Path) -> Option<IconPixels> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => png(&std::fs::read(path).ok()?),
        "icns" => png(largest_png(&std::fs::read(path).ok()?)?),
        "ico" => shell::icon(path.to_str()?, 256),
        _ => None,
    }
}

/// Também lê os outros formatos de imagem que o Windows conhece.
pub fn png(content: &[u8]) -> Option<IconPixels> {
    render::decode(content, MAX_PIXELS).map(shell::fit)
}

/// A maior imagem de um `.icns`, o formato de ícones do Mac: blocos com tipo, tamanho e
/// conteúdo. As imagens grandes são PNG; as antigas, sem PNG, não são lidas.
fn largest_png(file: &[u8]) -> Option<&[u8]> {
    let mut rest = file.strip_prefix(b"icns")?.get(4..)?;
    let mut largest: Option<&[u8]> = None;
    while let Some(size) = rest.get(4..8) {
        let size = u32::from_be_bytes(size.try_into().ok()?) as usize;
        let Some(content) = rest.get(8..size) else { break };
        if content.starts_with(PNG) && largest.is_none_or(|known| width(content) > width(known)) {
            largest = Some(content);
        }
        rest = &rest[size..];
    }
    largest
}

/// Largura escrita no começo de um PNG.
fn width(png: &[u8]) -> u32 {
    png.get(16..20).and_then(|bytes| bytes.try_into().ok()).map_or(0, u32::from_be_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_name_ignores_case() {
        let files: Vec<PathBuf> =
            ["C:\\i\\BRAVE.png", "C:\\i\\Lixeira cheia.icns", "C:\\i\\vs.code.png"].map(PathBuf::from).into();
        let found = |name| matching(&files, name).next();
        assert_eq!(found("Brave"), Some(&files[0]));
        assert_eq!(found("lixeira cheia"), Some(&files[1]));
        assert_eq!(found("Lixeira"), None);
        assert_eq!(found("vs.code"), Some(&files[2]));
    }

    #[test]
    fn theme_comes_before_the_common_icon() {
        let names = ["Lixeira cheia", "", "Lixeira"];
        let dark = ["Lixeira cheia dark", "Lixeira cheia", "Lixeira dark", "Lixeira"];
        assert_eq!(candidates(&names, true), dark);
        assert_eq!(candidates(&["Brave"], false), ["Brave light", "Brave"]);
    }

    fn png(width: u32) -> Vec<u8> {
        [PNG, &[0; 8], &width.to_be_bytes(), &[0; 4]].concat()
    }

    fn icns(blocks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut file = b"icns\0\0\0\0".to_vec();
        for (kind, content) in blocks {
            file.extend(*kind);
            file.extend((content.len() as u32 + 8).to_be_bytes());
            file.extend(*content);
        }
        file
    }

    #[test]
    fn icns_gives_its_largest_png() {
        let file =
            icns(&[(b"ic07", &png(128)), (b"ic10", &png(1024)), (b"ic08", &png(256)), (b"is32", &[9; 40])]);
        assert_eq!(largest_png(&file), Some(&png(1024)[..]));
        assert_eq!(largest_png(&icns(&[(b"is32", &[9; 40])])), None);
        assert_eq!(largest_png(b"outra coisa"), None);
    }

    /// O mesmo desenho em `.png` e dentro de um `.icns`, lidos do disco.
    #[test]
    fn real_files_are_read() {
        use crate::render::{color, snapshot::Snapshot};
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let folder = Path::new("target/snapshots");
        std::fs::create_dir_all(folder).unwrap();
        let (image, bundle) = (folder.join("icone-teste.png"), folder.join("icone-teste.icns"));
        let target = Snapshot::new(512, 512).unwrap();
        let area = windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
            right: 512.0,
            bottom: 512.0,
            ..Default::default()
        };
        target.surface.draw(|surface| surface.fill_round(area, 0.0, color(1.0, 0.0, 0.0, 1.0))).unwrap();
        target.save(&image).unwrap();
        std::fs::write(&bundle, icns(&[(b"ic09", &std::fs::read(&image).unwrap())])).unwrap();
        for path in [&image, &bundle] {
            let icon = read(path).unwrap();
            assert_eq!((icon.width, icon.height), (MAX_PIXELS, MAX_PIXELS));
            assert_eq!(icon.data[..4], [0, 0, 255, 255]);
            std::fs::remove_file(path).unwrap();
        }
    }

    #[test]
    fn damaged_icns_does_not_break() {
        let file = icns(&[(b"ic07", &png(128)), (b"ic10", &png(1024))]);
        assert_eq!(largest_png(&file[..file.len() - 5]), Some(&png(128)[..]));
        // Tamanho menor que o próprio cabeçalho.
        assert_eq!(largest_png(b"icns\0\0\0\0ic07\0\0\0\0resto"), None);
    }
}
