//! O que havia antes da troca, para poder desfazer. Gravado antes de qualquer mudança.

use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io::ErrorKind, path::Path};

const FILE: &str = "originals.toml";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Originals {
    /// Pelo caminho do atalho.
    pub shortcuts: BTreeMap<String, Shortcut>,
    /// Pelo código do lugar: nome e conteúdo dos valores que existiam no registro.
    pub places: BTreeMap<String, BTreeMap<String, String>>,
    /// Pelo caminho da pasta: se ela já estava marcada como somente leitura.
    pub folders: BTreeMap<String, bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shortcut {
    pub icon: String,
    pub index: i32,
    /// Nome da cópia do atalho inteiro. Vazio se não há.
    pub copy: String,
    /// Data do atalho logo depois da troca. Se ainda for a mesma, a cópia pode voltar inteira.
    pub written: i64,
}

impl Originals {
    /// Um arquivo ilegível é um erro: seguir sem ele faria perder os ícones originais.
    pub fn load(folder: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(folder.join(FILE)) {
            Ok(text) => toml::from_str(&text).map_err(|error| error.to_string()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.to_string()),
        }
    }

    pub fn save(&self, folder: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|error| error.to_string())?;
        super::write(&folder.join(FILE), text.as_bytes()).map_err(|error| error.to_string())
    }

    pub fn is_empty(&self) -> bool {
        self.shortcuts.is_empty() && self.places.is_empty() && self.folders.is_empty()
    }
}
