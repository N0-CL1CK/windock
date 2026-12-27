//! Fonte da interface: procurada na pasta do programa e depois entre as do Windows.

use super::GPU;
use std::{cell::RefCell, path::Path};
use windows::Win32::{Foundation::E_FAIL, Graphics::DirectWrite::*};
use windows::core::{BOOL, HSTRING, Interface, Result};

const DEFAULT: &str = "Segoe UI";
/// A partir deste tamanho vale o desenho para títulos, quando a fonte tem um.
const DISPLAY_SIZE: f32 = 20.0;

thread_local! {
    static CHOICE: RefCell<String> = RefCell::new(DEFAULT.to_owned());
}

pub struct Fonts {
    /// `None` para as fontes do Windows.
    collection: Option<IDWriteFontCollection>,
    text: HSTRING,
    display: HSTRING,
}

/// Troca a fonte da interface. Se ela não existir, fica a do Windows.
pub fn set_font(name: &str) {
    if CHOICE.with_borrow(|current| current == name) {
        return;
    }
    CHOICE.set(name.to_owned());
    if let Some(gpu) = GPU.with_borrow(Clone::clone) {
        gpu.fonts.replace(Fonts::chosen(&gpu.write));
    }
}

/// Informa se a fonte está na pasta do programa ou no Windows.
pub fn font_available(name: &str) -> bool {
    let factory = unsafe { DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED) };
    factory.is_ok_and(|write| Fonts::find(&write, name, &crate::config::fonts_folder()).is_some())
}

impl Fonts {
    pub fn chosen(write: &IDWriteFactory) -> Self {
        let name = CHOICE.with_borrow(Clone::clone);
        Self::find(write, &name, &crate::config::fonts_folder()).unwrap_or_else(|| Self {
            collection: None,
            text: DEFAULT.into(),
            display: DEFAULT.into(),
        })
    }

    fn find(write: &IDWriteFactory, name: &str, folder: &Path) -> Option<Self> {
        let own = private(write, folder).ok().and_then(|own| Self::within(&own, name, true));
        own.or_else(|| {
            let mut system = None;
            unsafe { write.GetSystemFontCollection(&mut system, false) }.ok()?;
            Self::within(&system?, name, false)
        })
    }

    /// Fontes como a SF Pro têm uma família para textos e outra para títulos.
    fn within(collection: &IDWriteFontCollection, name: &str, own: bool) -> Option<Self> {
        let family = |variant: &str| {
            [format!("{name} {variant}"), name.to_owned()].into_iter().map(HSTRING::from).find(|family| {
                let (mut index, mut exists) = (0, BOOL::default());
                let found = unsafe { collection.FindFamilyName(family, &mut index, &mut exists) };
                found.is_ok() && exists.as_bool()
            })
        };
        let (text, display) = (family("Text")?, family("Display")?);
        Some(Self { collection: own.then(|| collection.clone()), text, display })
    }

    /// Família para um texto de `size` pixels a 100%.
    pub fn family(&self, size: f32) -> (&HSTRING, Option<&IDWriteFontCollection>) {
        let family = if size < DISPLAY_SIZE { &self.text } else { &self.display };
        (family, self.collection.as_ref())
    }
}

/// Lê as fontes de uma pasta sem instalá-las no Windows.
fn private(write: &IDWriteFactory, folder: &Path) -> Result<IDWriteFontCollection> {
    let files: Vec<_> = std::fs::read_dir(folder)
        .map_err(|_| E_FAIL)?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
            extension == "otf" || extension == "ttf"
        })
        .collect();
    unsafe {
        let factory: IDWriteFactory5 = write.cast()?;
        let builder = factory.CreateFontSetBuilder()?;
        for path in files {
            let added = factory
                .CreateFontFileReference(&HSTRING::from(path.as_path()), None)
                .and_then(|file| builder.AddFontFile(&file));
            if let Err(error) = added {
                eprintln!("fonte ignorada: {}: {error}", path.display());
            }
        }
        factory.CreateFontCollectionFromFontSet(&builder.CreateFontSet()?)?.cast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_comes_first_and_missing_fonts_fall_back() {
        let write: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }.unwrap();
        let folder = std::env::temp_dir().join("macos-gui-fontes-teste");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::copy("C:/Windows/Fonts/georgia.ttf", folder.join("georgia.ttf")).unwrap();
        std::fs::write(folder.join("quebrada.ttf"), "x").unwrap();

        let own = Fonts::find(&write, "Georgia", &folder).unwrap();
        assert!(own.collection.is_some());
        let system = Fonts::find(&write, "Arial", &folder).unwrap();
        assert!(system.collection.is_none());
        assert_eq!(system.family(12.0).0, "Arial");
        assert!(Fonts::find(&write, "Fonte que não existe", &folder).is_none());
        // Uma família para textos e outra para títulos.
        let sitka = Fonts::find(&write, "Sitka", &folder);
        if let Some(sitka) = sitka {
            assert_eq!(
                (sitka.family(12.0).0, sitka.family(30.0).0),
                (&"Sitka Text".into(), &"Sitka Display".into())
            );
        }
        drop(own);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
