//! Hardened 24-bit Windows BMP parser -> 400x300 3-Color E-Ink (Black & Red planes).
//! Validates header, dimensions, and byte bounds to prevent OOM or buffer overflows.

use anyhow::{bail, ensure, Result};

pub const EPD_WIDTH: usize = 400;
pub const EPD_HEIGHT: usize = 300;
pub const PLANE_BYTES: usize = (EPD_WIDTH * EPD_HEIGHT) / 8; // 15,000 bytes
pub const MAX_BMP_BYTES: usize = 400_000; // Expected ~360,054 bytes for 400x300x24bpp

pub struct EinkPlanes {
    pub black: Vec<u8>, // 0 = black pixel, 1 = white
    pub red: Vec<u8>,   // 0 = red pixel,   1 = no red
}

pub fn decode_bmp_to_eink_planes(data: &[u8]) -> Result<EinkPlanes> {
    ensure!(
        data.len() >= 54 && data.len() <= MAX_BMP_BYTES,
        "Invalid BMP size: {} bytes",
        data.len()
    );
    ensure!(&data[0..2] == b"BM", "Invalid BMP signature");

    let pixel_offset = u32::from_le_bytes([data[10], data[11], data[12], data[13]]) as usize;
    let width = i32::from_le_bytes([data[18], data[19], data[20], data[21]]);
    let height_raw = i32::from_le_bytes([data[22], data[23], data[24], data[25]]);
    let bpp = u16::from_le_bytes([data[28], data[29]]);
    let compression = u32::from_le_bytes([data[30], data[31], data[32], data[33]]);

    let top_down = height_raw < 0;
    let height = height_raw.unsigned_abs() as usize;

    ensure!(
        width as usize == EPD_WIDTH && height == EPD_HEIGHT,
        "Expected 400x300 BMP, got {}x{}",
        width,
        height
    );
    ensure!(bpp == 24, "Expected 24-bit BMP, got {} bpp", bpp);
    ensure!(compression == 0, "Compressed BMP is not supported");

    let row_stride = (EPD_WIDTH * 3 + 3) & !3;
    let needed = pixel_offset
        .checked_add(row_stride * EPD_HEIGHT)
        .ok_or_else(|| anyhow::anyhow!("BMP offset overflow"))?;
    if data.len() < needed {
        bail!("Truncated BMP payload: {} < {}", data.len(), needed);
    }

    let mut black = vec![0xFFu8; PLANE_BYTES];
    let mut red = vec![0xFFu8; PLANE_BYTES];

    for y in 0..EPD_HEIGHT {
        let src_y = if top_down { y } else { EPD_HEIGHT - 1 - y };
        let row_start = pixel_offset + src_y * row_stride;

        for x in 0..EPD_WIDTH {
            let px = row_start + x * 3;
            let b = data[px];
            let g = data[px + 1];
            let r = data[px + 2];

            let bit_idx = y * EPD_WIDTH + x;
            let byte_idx = bit_idx / 8;
            let bit_mask = 0x80u8 >> (bit_idx % 8);

            // Classify pixel into Red, Black, or White
            if r > 150 && g < 90 && b < 90 {
                red[byte_idx] &= !bit_mask; // Red ink ON (active low)
            } else if (r as u16 + g as u16 + b as u16) < 380 {
                black[byte_idx] &= !bit_mask; // Black ink ON (active low)
            }
        }
    }

    Ok(EinkPlanes { black, red })
}
