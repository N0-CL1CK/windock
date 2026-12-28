//! Ícones que o Windows guarda por usuário: os dos atalhos, os das pastas e os de lugares como a
//! Lixeira e os discos.

use super::shell;
use std::{
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use windows::Win32::{
    Storage::FileSystem::*,
    System::{Com::*, Registry::*},
    UI::Shell::*,
};
use windows::core::{GUID, HSTRING, Interface, Result};

/// Arquivo e posição do ícone dentro dele. Sem arquivo, vale o ícone do destino do atalho.
pub type Location = (String, i32);

pub struct Shortcut {
    /// O programa que o atalho abre. `None` para pastas, documentos e atalhos que não devem mudar.
    pub program: Option<String>,
    pub has_arguments: bool,
    pub icon: Location,
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as *const _));
        text.map(PathBuf::from)
    }
}

pub fn desktop() -> Option<PathBuf> {
    known_folder(&FOLDERID_Desktop)
}

/// Atalhos do Menu Iniciar que são só do usuário.
pub fn start_menu() -> Option<PathBuf> {
    known_folder(&FOLDERID_Programs)
}

/// Letras dos discos fixos.
pub fn drives() -> Vec<char> {
    let present = unsafe { GetLogicalDrives() };
    ('A'..='Z')
        .enumerate()
        .filter(|&(i, _)| present & (1 << i) != 0)
        .map(|(_, letter)| letter)
        // 3 é o disco fixo.
        .filter(|letter| unsafe { GetDriveTypeW(&HSTRING::from(format!("{letter}:\\"))) } == 3)
        .collect()
}

fn attributes(path: &Path) -> u32 {
    std::fs::metadata(path).map_or(0, |data| data.file_attributes())
}

pub fn set_read_only(path: &Path, on: bool) -> Result<()> {
    set_attributes(path, FILE_ATTRIBUTE_READONLY, on)
}

/// Oculto e de sistema, como o Windows deixa os arquivos dele.
pub fn set_hidden(path: &Path, on: bool) -> Result<()> {
    set_attributes(path, FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM, on)
}

fn set_attributes(path: &Path, changed: FILE_FLAGS_AND_ATTRIBUTES, on: bool) -> Result<()> {
    let current = attributes(path);
    let wanted = if on { current | changed.0 } else { current & !changed.0 };
    unsafe { SetFileAttributesW(&HSTRING::from(path), FILE_FLAGS_AND_ATTRIBUTES(wanted)) }
}

fn load(path: &Path) -> Result<IShellLinkW> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?.Load(&HSTRING::from(path), STGM_READ)?;
        Ok(link)
    }
}

pub fn shortcut(path: &Path) -> Result<Shortcut> {
    let link = load(path)?;
    let text = |buffer: &[u16]| {
        String::from_utf16_lossy(&buffer[..buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len())])
    };
    let (mut icon, mut index, mut arguments) = ([0u16; 1024], 0, [0u16; 1024]);
    unsafe {
        link.GetIconLocation(&mut icon, &mut index)?;
        link.GetArguments(&mut arguments)?;
    }
    // Atalhos ligados ao instalador (MSI) podem perder essa ligação ao ser regravados.
    let installer =
        unsafe { link.cast::<IShellLinkDataList>()?.GetFlags()? } & SLDF_HAS_DARWINID.0 as u32 != 0;
    let program = path
        .to_str()
        .filter(|_| !installer)
        .and_then(|path| shell::resolve(path).ok()?)
        .map(|identity| identity.target)
        .filter(|target| target.starts_with("shell:") || target.to_lowercase().ends_with(".exe"));
    Ok(Shortcut { program, has_arguments: arguments[0] != 0, icon: (text(&icon), index) })
}

pub fn set_shortcut_icon(path: &Path, (file, index): &Location) -> Result<()> {
    let link = load(path)?;
    unsafe {
        link.SetIconLocation(&HSTRING::from(file.as_str()), *index)?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(path), true)
    }
}

/// Pede ao Windows para desenhar o atalho ou a pasta de novo.
pub fn item_changed(path: &Path) {
    let path = HSTRING::from(path);
    unsafe { SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, Some(path.as_ptr().cast()), None) };
}

/// Pede ao Windows para reler os ícones do registro. Redesenha a área de trabalho inteira.
pub fn places_changed() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// Em que parte do registro fica a chave.
#[derive(Debug, Clone, Copy)]
pub enum Hive {
    User,
    /// Vale para todas as contas. Só um administrador grava.
    Machine,
}

impl Hive {
    fn key(self) -> HKEY {
        match self {
            Hive::User => HKEY_CURRENT_USER,
            Hive::Machine => HKEY_LOCAL_MACHINE,
        }
    }
}

/// Texto gravado no registro, sem expandir variáveis.
pub fn value(hive: Hive, key: &str, name: &str) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let out = Some(buffer.as_mut_ptr().cast());
    unsafe { RegGetValueW(hive.key(), &key, &name, flags, None, out, Some(&mut size)) }.ok().ok()?;
    let len = buffer.iter().position(|&c| c == 0)?;
    Some(String::from_utf16_lossy(&buffer[..len]))
}

/// Grava ou, com `None`, apaga o valor.
pub fn set_value(hive: Hive, key: &str, name: &str, value: Option<&str>) -> Result<()> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let Some(value) = value else {
        return unsafe { RegDeleteKeyValueW(hive.key(), &key, &name) }.ok();
    };
    let text: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let (data, size) = (Some(text.as_ptr().cast()), size_of_val(&text[..]) as u32);
    unsafe { RegSetKeyValueW(hive.key(), &key, &name, REG_EXPAND_SZ.0, data, size) }.ok()
}

/// Apaga a chave que ficou sem valores: vazia, ela esconderia o ícone padrão do Windows.
pub fn remove_empty_key(hive: Hive, key: &str) {
    let path = HSTRING::from(key);
    let (mut key, mut keys, mut values) = (HKEY::default(), 0, 0);
    unsafe {
        if RegOpenKeyExW(hive.key(), &path, None, KEY_READ, &mut key).is_err() {
            return;
        }
        let (keys_out, values_out) = (Some(&raw mut keys), Some(&raw mut values));
        let read =
            RegQueryInfoKeyW(key, None, None, None, keys_out, None, None, values_out, None, None, None, None);
        let _ = RegCloseKey(key);
        if read.is_ok() && keys == 0 && values == 0 {
            let _ = RegDeleteKeyW(hive.key(), &path);
        }
    }
}
