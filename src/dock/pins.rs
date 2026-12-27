//! Apps fixados e sua ordem. Só a dock grava este arquivo.

use super::items::{Item, Kind};
use crate::config;
use serde::{Deserialize, Serialize};
use std::{io, path::PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    pub name: String,
    pub key: String,
    pub target: String,
    pub icon: String,
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    pin: Vec<Pin>,
}

fn path() -> PathBuf {
    config::path().with_file_name("pins.toml")
}

/// `None` se a dock ainda não gravou nada.
pub fn load() -> Option<Vec<Pin>> {
    let text = std::fs::read_to_string(path()).ok()?;
    match toml::from_str::<File>(&text) {
        Ok(file) => Some(file.pin),
        Err(error) => {
            eprintln!("lista de apps fixados ignorada: {error}");
            None
        }
    }
}

/// O primeiro item é sempre o Explorador e não precisa ser gravado.
pub fn save(items: &[Item]) -> io::Result<()> {
    let pin = items.iter().skip(1).filter(|item| item.kind == Kind::Pinned).map(Item::to_pin).collect();
    let text = toml::to_string(&File { pin }).map_err(io::Error::other)?;
    let path = path();
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    // Grava ao lado e troca, para nunca deixar um arquivo pela metade.
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, text)?;
    std::fs::rename(temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_survive_round_trip() {
        let pin = Pin {
            name: "Edição \"1\"".into(),
            key: "c:\\a b.exe".into(),
            target: "C:\\A b.exe".into(),
            icon: "C:\\A b.exe".into(),
        };
        let text = toml::to_string(&File { pin: vec![pin.clone()] }).unwrap();
        assert_eq!(toml::from_str::<File>(&text).unwrap().pin, [pin]);
        assert!(toml::from_str::<File>(&toml::to_string(&File::default()).unwrap()).unwrap().pin.is_empty());
    }
}
