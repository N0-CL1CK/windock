//! Desenha fora da tela e grava um PNG. Só para testes: permite ver uma tela sem abrir janela.

use super::{Gpu, Surface, bitmap_properties};
use std::path::Path;
use windows::Win32::Graphics::Direct2D::{Common::D2D_SIZE_U, *};
use windows::core::Result;

pub struct Snapshot {
    pub surface: Surface,
    target: ID2D1Bitmap1,
    width: u32,
    height: u32,
}

impl Snapshot {
    pub fn new(width: u32, height: u32) -> Result<Self> {
        let surface = Surface::with_context(Gpu::shared()?)?;
        let size = D2D_SIZE_U { width, height };
        let options = bitmap_properties(D2D1_BITMAP_OPTIONS_TARGET);
        let target = unsafe { surface.context.CreateBitmap(size, None, 0, &options)? };
        unsafe { surface.context.SetTarget(&target) };
        Ok(Self { surface, target, width, height })
    }

    /// Pixels RGBA, já compostos sobre um fundo de duas cores que simula janelas atrás.
    pub fn pixels(&self) -> Result<Vec<u8>> {
        unsafe {
            let size = D2D_SIZE_U { width: self.width, height: self.height };
            let options = bitmap_properties(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW);
            let copy = self.surface.context.CreateBitmap(size, None, 0, &options)?;
            copy.CopyFromBitmap(None, &self.target, None)?;
            let mapped = copy.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut out = Vec::with_capacity((self.width * self.height * 4) as usize);
            for y in 0..self.height as usize {
                let row = std::slice::from_raw_parts(
                    mapped.bits.add(y * mapped.pitch as usize),
                    self.width as usize * 4,
                );
                for (x, p) in row.as_chunks::<4>().0.iter().enumerate() {
                    let back: [u32; 3] =
                        if (x / 40 + y / 40) % 2 == 0 { [52, 84, 120] } else { [70, 108, 96] };
                    let rest = 255 - p[3] as u32;
                    let mix = |c: u8, b: u32| (c as u32 + b * rest / 255).min(255) as u8;
                    out.extend([mix(p[2], back[0]), mix(p[1], back[1]), mix(p[0], back[2]), 255]);
                }
            }
            copy.Unmap()?;
            Ok(out)
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let rgba = self.pixels()?;
        std::fs::write(path, png(self.width, self.height, &rgba)).expect("gravar a captura");
        Ok(())
    }
}

/// PNG sem compressão: basta para conferir uma tela.
fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut raw = Vec::new();
    for row in rgba.chunks(width as usize * 4) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut zlib = vec![0x78, 0x01];
    let blocks = raw.chunks(65_535);
    let last = blocks.len() - 1;
    for (i, block) in blocks.enumerate() {
        let len = block.len() as u16;
        zlib.push((i == last) as u8);
        zlib.extend(len.to_le_bytes());
        zlib.extend((!len).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in &raw {
        a = (a + byte as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    zlib.extend(((b << 16) | a).to_be_bytes());

    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let body = [kind.as_slice(), data].concat();
        out.extend_from_slice(&body);
        let crc = body.iter().fold(!0u32, |crc, &byte| {
            (0..8).fold(crc ^ byte as u32, |c, _| if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 })
        });
        out.extend((!crc).to_be_bytes());
    };
    let header = [&width.to_be_bytes()[..], &height.to_be_bytes()[..], &[8, 6, 0, 0, 0]].concat();
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &zlib);
    chunk(b"IEND", &[]);
    out
}
