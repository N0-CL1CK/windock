//! Desfaz as pastas que uma versão anterior trocou uma a uma, com um `desktop.ini` em cada. Hoje a
//! troca é uma só, em `all_folders.rs`.

use super::{Target, originals::Originals};
use crate::platform::shell_icons;
use std::path::Path;

const HEADER: &str = "[.ShellClassInfo]";
const FIELD: &str = "IconResource=";

impl Target {
    /// Com a opção ligada, espera a troca de todas: até lá, a pasta voltaria ao ícone do Windows.
    pub(super) fn undo_folders(&self, enabled: bool, originals: &mut Originals) -> Result<(), String> {
        if originals.folders.is_empty() || (enabled && !(self.all_folders)()) {
            return Ok(());
        }
        for (key, was_read_only) in originals.folders.clone() {
            if let Err(error) = self.undo_folder(Path::new(&key), was_read_only) {
                eprintln!("pasta não desfeita: {key}: {error}");
                continue;
            }
            originals.folders.remove(&key);
            originals.save(&self.store)?;
        }
        Ok(())
    }

    /// Uma pasta apagada, ou que recebeu depois um ícone próprio, fica como está.
    fn undo_folder(&self, path: &Path, was_read_only: bool) -> std::io::Result<()> {
        let ini = path.join("desktop.ini");
        let Some(text) = read(&ini)? else { return Ok(()) };
        if !icon_of(&text).is_some_and(|icon| self.is_ours(icon)) {
            return Ok(());
        }
        write(&ini, &without_icon(&text))?;
        if !was_read_only {
            shell_icons::set_read_only(path, false)?;
        }
        shell_icons::item_changed(path);
        Ok(())
    }
}

fn read(ini: &Path) -> std::io::Result<Option<String>> {
    let content = match std::fs::read(ini) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    Ok(Some(match content.strip_prefix(&[0xFF, 0xFE]) {
        Some(text) => {
            let units: Vec<u16> =
                text.as_chunks::<2>().0.iter().map(|&unit| u16::from_le_bytes(unit)).collect();
            String::from_utf16_lossy(&units)
        }
        None => String::from_utf8_lossy(&content).into_owned(),
    }))
}

/// Grava em UTF-16, que o Windows lê com acentos. Sem conteúdo, apaga o arquivo.
fn write(ini: &Path, text: &str) -> std::io::Result<()> {
    if ini.exists() {
        // O Windows recusa regravar um arquivo oculto.
        shell_icons::set_hidden(ini, false)?;
        if text.is_empty() {
            return std::fs::remove_file(ini);
        }
    } else if text.is_empty() {
        return Ok(());
    }
    let content: Vec<u8> =
        [0xFEFF].into_iter().chain(text.encode_utf16()).flat_map(|unit| unit.to_le_bytes()).collect();
    std::fs::write(ini, content)?;
    Ok(shell_icons::set_hidden(ini, true)?)
}

fn icon_of(text: &str) -> Option<&str> {
    text.lines().find_map(|line| line.trim().strip_prefix(FIELD))
}

/// Tira a linha do ícone. O próprio Windows guarda outras coisas no arquivo, que ficam.
fn without_icon(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|line| !line.trim().starts_with(FIELD)).collect();
    if lines.iter().all(|line| line.trim().is_empty() || line.trim() == HEADER) {
        return String::new();
    }
    lines.iter().map(|line| format!("{line}\r\n")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_lines_are_kept() {
        let ours = "[.ShellClassInfo]\r\nIconResource=C:\\a.ico,0\r\n";
        assert_eq!(icon_of(ours), Some("C:\\a.ico,0"));
        assert_eq!(without_icon(ours), "");
        let extended = format!("{ours}[ViewState]\r\nMode=\r\n");
        assert_eq!(without_icon(&extended), "[.ShellClassInfo]\r\n[ViewState]\r\nMode=\r\n");
    }
}
