//! Atalhos fixados, ícones, nomes e abertura de apps.

use super::windows::AppIdentity;
use std::{ffi::c_void, path::Path};
use windows::Win32::{
    Foundation::{HWND, PROPERTYKEY, SIZE},
    Graphics::Gdi::*,
    Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_FileDescription},
    System::Com::{StructuredStorage::PropVariantToStringAlloc, *},
    UI::{
        Shell::{PropertiesSystem::*, *},
        WindowsAndMessaging::SW_SHOWNORMAL,
    },
};
use windows::core::{HSTRING, Interface, PWSTR, Result, w};

pub const TRASH_ICON: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";
/// Engrenagem das Configurações do Windows.
pub const SETTINGS_ICON: &str =
    "shell:AppsFolder\\windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel";
pub const TRASH_FOLDER: &str = "shell:RecycleBinFolder";

/// Imagem BGRA com alfa pré-multiplicado.
#[derive(Clone, PartialEq)]
pub struct IconPixels {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

pub struct Shortcut {
    pub name: String,
    pub path: String,
    pub identity: AppIdentity,
}

/// Apps fixados na barra de tarefas do Windows.
pub fn pinned() -> Vec<Shortcut> {
    let folder = Path::new(&std::env::var_os("APPDATA").unwrap_or_default())
        .join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar");
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut paths: Vec<_> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
        .collect();
    paths.sort();
    paths
        .iter()
        .filter_map(|path| {
            let path_text = path.to_str()?;
            Some(Shortcut {
                name: path.file_stem()?.to_str()?.to_owned(),
                path: path_text.to_owned(),
                identity: resolve(path_text).ok()??,
            })
        })
        .collect()
}

/// Se `exe` é este programa.
pub fn is_own(exe: &str) -> bool {
    std::env::current_exe().is_ok_and(|own| own.as_os_str().eq_ignore_ascii_case(exe))
}

pub fn explorer_path() -> String {
    format!("{}\\explorer.exe", std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()))
}

pub(super) fn resolve(shortcut: &str) -> Result<Option<AppIdentity>> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?.Load(&HSTRING::from(shortcut), STGM_READ)?;
        let mut buffer = [0u16; 1024];
        let _ = link.GetPath(&mut buffer, std::ptr::null_mut(), 0);
        let len = buffer.iter().position(|&c| c == 0).unwrap_or(0);
        if len > 0 {
            return Ok(Some(AppIdentity::from_exe(&String::from_utf16_lossy(&buffer[..len]))));
        }
        let aumid = property(&link.cast::<IPropertyStore>()?, &PKEY_AppUserModel_ID);
        Ok(aumid.map(|id| match id.as_str() {
            "Microsoft.Windows.Explorer" => AppIdentity::from_exe(&explorer_path()),
            _ => AppIdentity::from_aumid(&id),
        }))
    }
}

pub fn window_aumid(hwnd: HWND) -> Option<String> {
    let store: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(hwnd) }.ok()?;
    property(&store, &PKEY_AppUserModel_ID)
}

fn property(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
    unsafe {
        let value = store.GetValue(key).ok()?;
        take(PropVariantToStringAlloc(&value).ok()?).filter(|text| !text.is_empty())
    }
}

/// Copia e libera um texto alocado pelo Windows.
fn take(text: PWSTR) -> Option<String> {
    unsafe {
        let copy = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as *const c_void));
        copy
    }
}

pub fn display_name(target: &str) -> String {
    if is_own(target) {
        return "Configurações".into();
    }
    let query = || -> Option<String> {
        unsafe {
            let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(target), None).ok()?;
            item.GetString(&PKEY_FileDescription)
                .ok()
                .and_then(take)
                .filter(|name| !name.trim().is_empty())
                .or_else(|| take(item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?))
        }
    };
    query().unwrap_or_else(|| {
        Path::new(target).file_stem().map_or_else(|| target.to_owned(), |s| s.to_string_lossy().into_owned())
    })
}

pub fn icon(target: &str, size: i32) -> Option<IconPixels> {
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(target), None).ok()?;
        let bitmap = factory.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY).ok()?;
        let pixels = read_pixels(bitmap);
        let _ = DeleteObject(bitmap.into());
        pixels.map(|icon| reshape_plate(trim(icon)))
    }
}

unsafe fn read_pixels(bitmap: HBITMAP) -> Option<IconPixels> {
    unsafe {
        let mut info = BITMAP::default();
        GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&raw mut info as *mut c_void));
        let (width, height) = (info.bmWidth, info.bmHeight.abs());
        if width <= 0 || height <= 0 {
            return None;
        }
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut data = vec![0u8; (width * height * 4) as usize];
        let dc = GetDC(None);
        let buffer = data.as_mut_ptr() as *mut c_void;
        let lines = GetDIBits(dc, bitmap, 0, height as u32, Some(buffer), &mut header, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        if lines == 0 {
            return None;
        }
        normalize_alpha(&mut data);
        Some(IconPixels { width: width as u32, height: height as u32, data })
    }
}

/// O Windows devolve ora alfa pré-multiplicado, ora alfa simples, ora nenhum alfa.
fn normalize_alpha(data: &mut [u8]) {
    let pixels = data.as_chunks_mut::<4>().0;
    if pixels.iter().all(|p| p[3] == 0) {
        pixels.iter_mut().for_each(|p| p[3] = 255);
    } else if pixels.iter().any(|p| p[..3].iter().any(|&c| c > p[3])) {
        for p in pixels {
            let alpha = p[3] as u16;
            p[..3].iter_mut().for_each(|c| *c = (*c as u16 * alpha / 255) as u8);
        }
    }
}

/// Menor quadrado que contém os pixels aceitos por `used`: posição e lado.
fn content_square(icon: &IconPixels, used: impl Fn(&[u8; 4]) -> bool) -> Option<(usize, usize, usize)> {
    let (width, height) = (icon.width as usize, icon.height as usize);
    let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
    for (i, _) in icon.data.as_chunks::<4>().0.iter().enumerate().filter(|(_, p)| used(p)) {
        let (x, y) = (i % width, i / width);
        left = left.min(x);
        right = right.max(x + 1);
        top = top.min(y);
        bottom = bottom.max(y + 1);
    }
    let side = right.saturating_sub(left).max(bottom.saturating_sub(top));
    if side == 0 || side > width.min(height) {
        return None;
    }
    let x = (left + right).saturating_sub(side).div_euclid(2).min(width - side);
    let y = (top + bottom).saturating_sub(side).div_euclid(2).min(height - side);
    Some((x, y, side))
}

fn crop(icon: &IconPixels, x: usize, y: usize, side: usize) -> IconPixels {
    let width = icon.width as usize;
    let data = (y..y + side)
        .flat_map(|row| &icon.data[(row * width + x) * 4..(row * width + x + side) * 4])
        .copied()
        .collect();
    IconPixels { width: side as u32, height: side as u32, data }
}

/// Apps sem ícone grande recebem um ícone pequeno no centro de uma imagem vazia.
/// Recorta essa sobra para que ele apareça do mesmo tamanho dos outros.
fn trim(icon: IconPixels) -> IconPixels {
    match content_square(&icon, |p| p[3] > 8) {
        Some((x, y, side)) if side * 10 <= icon.width.min(icon.height) as usize * 6 => {
            crop(&icon, x, y, side)
        }
        _ => icon,
    }
}

/// Deixa a imagem quadrada e tira a margem vazia, que os ícones do Mac trazem, para ela ficar
/// do tamanho das outras.
pub fn fit(image: IconPixels) -> IconPixels {
    let (width, height) = (image.width as usize, image.height as usize);
    let side = width.max(height);
    let (x, y) = ((side - width) / 2, (side - height) / 2);
    let mut data = vec![0u8; side * side * 4];
    for (row, line) in image.data.chunks_exact(width * 4).enumerate() {
        let start = ((y + row) * side + x) * 4;
        data[start..start + line.len()].copy_from_slice(line);
    }
    let icon = IconPixels { width: side as u32, height: side as u32, data };
    match content_square(&icon, |p| p[3] > 8) {
        Some((x, y, side)) => crop(&icon, x, y, side),
        None => icon,
    }
}

/// O Windows põe o ícone de apps empacotados sobre uma placa quadrada de cor única.
/// Aproxima o desenho e arredonda a placa, para combinar com os demais ícones.
fn reshape_plate(icon: IconPixels) -> IconPixels {
    let (width, height) = (icon.width as usize, icon.height as usize);
    let pixels = icon.data.as_chunks::<4>().0;
    let plate = pixels[0];
    let corners = [width - 1, (height - 1) * width, height * width - 1];
    if width != height || plate[3] != 255 || corners.iter().any(|&i| pixels[i] != plate) {
        return icon;
    }
    let differs = |p: &[u8; 4]| p.iter().zip(&plate).any(|(a, b)| a.abs_diff(*b) > 12);
    let Some((x, y, side)) = content_square(&icon, differs) else { return icon };
    let margin = (side * 3 / 10).min(x).min(y).min(width - x - side).min(height - y - side);
    let mut icon = crop(&icon, x - margin, y - margin, side + 2 * margin);
    round_corners(&mut icon);
    icon
}

fn round_corners(icon: &mut IconPixels) {
    let side = icon.width as f32;
    let radius = side * 0.225;
    for (i, pixel) in icon.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (i as u32 % icon.width) as f32 + 0.5;
        let y = (i as u32 / icon.width) as f32 + 0.5;
        let dx = (radius - x).max(x - (side - radius)).max(0.0);
        let dy = (radius - y).max(y - (side - radius)).max(0.0);
        let coverage = (radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
        pixel.iter_mut().for_each(|c| *c = (*c as f32 * coverage).round() as u8);
    }
}

/// Indica se o arquivo contém um ícone próprio.
pub fn has_icon(path: &str) -> bool {
    unsafe { ExtractIconExW(&HSTRING::from(path), -1, None, None, 0) > 0 }
}

pub fn launch(target: &str) {
    let target = HSTRING::from(target);
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        ShellExecuteW(None, w!("open"), &target, None, None, SW_SHOWNORMAL);
        CoUninitialize();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_alpha_is_premultiplied() {
        let mut data = vec![200, 100, 50, 128, 0, 0, 0, 0];
        normalize_alpha(&mut data);
        assert_eq!(data, [100, 50, 25, 128, 0, 0, 0, 0]);
    }

    #[test]
    fn missing_alpha_becomes_opaque() {
        let mut data = vec![200, 100, 50, 0];
        normalize_alpha(&mut data);
        assert_eq!(data, [200, 100, 50, 255]);
    }

    #[test]
    fn small_icon_is_trimmed() {
        let mut data = vec![0u8; 10 * 10 * 4];
        for y in 4..6 {
            for x in 3..7 {
                data[(y * 10 + x) * 4 + 3] = 255;
            }
        }
        let icon = trim(IconPixels { width: 10, height: 10, data });
        assert_eq!((icon.width, icon.height), (4, 4));
        assert_eq!(icon.data.len(), 4 * 4 * 4);
        assert_eq!(icon.data.chunks(4).filter(|p| p[3] == 255).count(), 8);
    }

    #[test]
    fn custom_image_becomes_square_without_margin() {
        // 10 x 4, com o desenho nas colunas 2 a 7.
        let mut data = vec![0u8; 10 * 4 * 4];
        for y in 0..4 {
            for x in 2..8 {
                data[(y * 10 + x) * 4 + 3] = 255;
            }
        }
        let icon = fit(IconPixels { width: 10, height: 4, data });
        assert_eq!((icon.width, icon.height, icon.data.len()), (6, 6, 6 * 6 * 4));
        assert_eq!(icon.data.chunks(4).filter(|p| p[3] == 255).count(), 24);
        assert_eq!((icon.data[3], icon.data[6 * 4 + 3]), (0, 255));
    }

    #[test]
    fn plate_is_zoomed_and_rounded() {
        let mut data = [40, 40, 40, 255].repeat(100 * 100);
        for y in 40..60 {
            for x in 40..60 {
                data[(y * 100 + x) * 4] = 250;
            }
        }
        let icon = reshape_plate(IconPixels { width: 100, height: 100, data });
        assert_eq!((icon.width, icon.height), (32, 32));
        assert_eq!(icon.data[3], 0);
        assert_eq!(icon.data[(16 * 32 + 16) * 4], 250);
    }

    #[test]
    fn icon_without_plate_is_unchanged() {
        let mut data = [40, 40, 40, 255].repeat(20 * 20);
        data[3] = 0;
        let icon = reshape_plate(IconPixels { width: 20, height: 20, data: data.clone() });
        assert_eq!(icon.data, data);
    }
}
