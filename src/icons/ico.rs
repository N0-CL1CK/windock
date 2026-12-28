//! Monta um arquivo `.ico`. Só matemática, sem chamadas ao Windows.

use crate::platform::shell::IconPixels;

/// Tamanhos que o Windows pede nas listas, na área de trabalho e em telas com escala.
const SIZES: [u32; 10] = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256];

/// `image` precisa ser quadrada, com alfa pré-multiplicado.
pub fn encode(image: &IconPixels) -> Vec<u8> {
    let mut file = Vec::new();
    // Reservado, tipo ícone e quantidade.
    for value in [0, 1, SIZES.len() as u16] {
        file.extend(value.to_le_bytes());
    }
    let mut images = Vec::new();
    let start = 6 + 16 * SIZES.len();
    for side in SIZES {
        let bitmap = bitmap(&resize(image, side as usize), side);
        // No cabeçalho, 256 é escrito como 0.
        file.extend([side as u8, side as u8, 0, 0, 1, 0, 32, 0]);
        file.extend((bitmap.len() as u32).to_le_bytes());
        file.extend(((start + images.len()) as u32).to_le_bytes());
        images.extend(bitmap);
    }
    file.extend(images);
    file
}

/// Cabeçalho, pixels de baixo para cima com alfa simples e a máscara de transparência.
fn bitmap(pixels: &[[f32; 4]], side: u32) -> Vec<u8> {
    let mask_row = side.div_ceil(32) as usize * 4;
    let mut data = Vec::new();
    data.extend(40u32.to_le_bytes());
    data.extend(side.to_le_bytes());
    // A altura inclui a máscara.
    data.extend((side * 2).to_le_bytes());
    data.extend([1, 0, 32, 0]);
    data.extend([0; 24]);
    let mut mask = Vec::new();
    for row in pixels.chunks_exact(side as usize).rev() {
        let mut bits = vec![0u8; mask_row];
        for (x, &[blue, green, red, alpha]) in row.iter().enumerate() {
            let alpha = alpha.round();
            if alpha <= 0.0 {
                bits[x / 8] |= 0x80 >> (x % 8);
                data.extend([0; 4]);
            } else {
                data.extend([blue, green, red].map(|c| (c * 255.0 / alpha).round().min(255.0) as u8));
                data.push(alpha as u8);
            }
        }
        mask.extend(bits);
    }
    data.extend(mask);
    data
}

/// Média ponderada dos pixels próximos, uma direção de cada vez.
fn resize(image: &IconPixels, side: usize) -> Vec<[f32; 4]> {
    let source = image.width as usize;
    let weights = weights(source, side);
    let pixels = image.data.as_chunks::<4>().0;
    let mix = |items: &[(usize, f32)], pixel: &dyn Fn(usize) -> [f32; 4]| {
        let mut sum = [0.0; 4];
        for &(i, weight) in items {
            sum.iter_mut().zip(pixel(i)).for_each(|(total, c)| *total += c * weight);
        }
        sum
    };
    let rows: Vec<[f32; 4]> = (0..source)
        .flat_map(|y| {
            weights.iter().map(move |items| mix(items, &|x| pixels[y * source + x].map(|c| c as f32)))
        })
        .collect();
    weights
        .iter()
        .flat_map(|items| {
            let rows = &rows;
            (0..side).map(move |x| mix(items, &|y| rows[y * side + x]))
        })
        .collect()
}

/// Para cada pixel novo, os antigos que o formam e o peso de cada um.
fn weights(source: usize, side: usize) -> Vec<Vec<(usize, f32)>> {
    let scale = source as f32 / side as f32;
    let reach = scale.max(1.0);
    (0..side)
        .map(|i| {
            let center = (i as f32 + 0.5) * scale;
            let first = (center - reach).floor().max(0.0) as usize;
            let last = ((center + reach).ceil() as usize).min(source);
            let items: Vec<_> = (first..last)
                .map(|j| (j, (1.0 - (j as f32 + 0.5 - center).abs() / reach).max(0.0)))
                .collect();
            let total: f32 = items.iter().map(|(_, weight)| weight).sum();
            items.into_iter().map(|(j, weight)| (j, weight / total)).collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solid_color_survives_every_size() {
        // Vermelho com metade da opacidade, pré-multiplicado.
        for source in [10, 256, 320] {
            let data = [0, 0, 128, 128].repeat((source * source) as usize);
            let image = IconPixels { width: source, height: source, data };
            for side in SIZES {
                let bitmap = bitmap(&resize(&image, side as usize), side);
                let pixels = &bitmap[40..40 + (side * side * 4) as usize];
                assert!(pixels.chunks(4).all(|p| p == [0, 0, 255, 128]), "{source} para {side}");
            }
        }
    }

    #[test]
    fn empty_pixels_are_masked_and_rows_are_flipped() {
        // Só a metade de cima é visível.
        let mut data = [10, 20, 30, 255].repeat(16 * 8);
        data.extend([0; 16 * 8 * 4]);
        let bitmap = bitmap(&resize(&IconPixels { width: 16, height: 16, data }, 16), 16);
        assert_eq!(bitmap.len(), 40 + 16 * 16 * 4 + 16 * 4);
        assert_eq!(bitmap[40..44], [0; 4]);
        assert_eq!(bitmap[40 + 15 * 16 * 4..][..4], [10, 20, 30, 255]);
        let mask = &bitmap[40 + 16 * 16 * 4..];
        assert_eq!((&mask[..2], &mask[15 * 4..][..2]), (&[255, 255][..], &[0, 0][..]));
    }
}
