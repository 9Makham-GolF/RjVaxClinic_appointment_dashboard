#![forbid(unsafe_code)]
//! Pure-Rust generator for Waveshare 4.2" 3-color E-Ink (400x300, Black/White/Red BMP).
//! Daily 15:00 ICT switch rule: at/after 15:00 ICT, renders the next open working day.

use chrono::{FixedOffset, Timelike, Utc};
use rjvax_core::{
    calculate_appointments, resolve_eink_display_date, ClinicState, IntervalGroup,
};
use std::env;
use std::fs;
use std::path::Path;

const WIDTH: usize = 400;
const HEIGHT: usize = 300;

#[derive(Clone, Copy)]
enum Color {
    White,
    Black,
    Red,
}

impl Color {
    fn bgr(self) -> [u8; 3] {
        match self {
            Color::White => [255, 255, 255],
            Color::Black => [0, 0, 0],
            Color::Red => [0, 0, 220],
        }
    }
}

struct Canvas {
    pixels: Vec<Color>,
}

impl Canvas {
    fn new() -> Self {
        Self {
            pixels: vec![Color::White; WIDTH * HEIGHT],
        }
    }

    fn set(&mut self, x: usize, y: usize, color: Color) {
        if x < WIDTH && y < HEIGHT {
            self.pixels[y * WIDTH + x] = color;
        }
    }

    fn fill_rect(&mut self, x0: usize, y0: usize, w: usize, h: usize, color: Color) {
        for y in y0..(y0 + h).min(HEIGHT) {
            for x in x0..(x0 + w).min(WIDTH) {
                self.set(x, y, color);
            }
        }
    }

    fn draw_hline(&mut self, x0: usize, y: usize, w: usize, color: Color) {
        for x in x0..(x0 + w).min(WIDTH) {
            self.set(x, y, color);
        }
    }

    fn draw_dashed_hline(&mut self, x0: usize, y: usize, w: usize, color: Color) {
        for x in x0..(x0 + w).min(WIDTH) {
            if ((x - x0) / 4) % 2 == 0 {
                self.set(x, y, color);
            }
        }
    }

    fn draw_char(&mut self, x: usize, y: usize, ch: char, scale: usize, color: Color) {
        let glyph = ascii_5x7(ch);
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if (bits >> (4 - col)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            self.set(x + col * scale + sx, y + row * scale + sy, color);
                        }
                    }
                }
            }
        }
    }

    fn draw_text(&mut self, mut x: usize, y: usize, text: &str, scale: usize, color: Color) {
        for ch in text.chars() {
            self.draw_char(x, y, ch, scale, color);
            x += 6 * scale;
        }
    }

    /// Export uncompressed 24-bit Windows BMP (bottom-up scanlines)
    fn to_bmp_bytes(&self) -> Vec<u8> {
        let row_bytes = (WIDTH * 3 + 3) & !3;
        let pixel_size = row_bytes * HEIGHT;
        let file_size = 54 + pixel_size;
        let mut out = Vec::with_capacity(file_size);

        // BITMAPFILEHEADER (14 bytes)
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(file_size as u32).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&54u32.to_le_bytes());

        // BITMAPINFOHEADER (40 bytes)
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(WIDTH as i32).to_le_bytes());
        out.extend_from_slice(&(HEIGHT as i32).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(pixel_size as u32).to_le_bytes());
        out.extend_from_slice(&2835u32.to_le_bytes());
        out.extend_from_slice(&2835u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());

        let pad = row_bytes - WIDTH * 3;
        for y in (0..HEIGHT).rev() {
            for x in 0..WIDTH {
                out.extend_from_slice(&self.pixels[y * WIDTH + x].bgr());
            }
            for _ in 0..pad {
                out.push(0);
            }
        }
        out
    }
}

fn ascii_5x7(c: char) -> [u8; 7] {
    match c.to_ascii_uppercase() {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '/' => [0x01, 0x02, 0x04, 0x04, 0x08, 0x10, 0x00],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '>' => [0x10, 0x08, 0x04, 0x02, 0x04, 0x08, 0x10],
        _ => [0x00; 7],
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let state_path = args.get(1).map(|s| s.as_str()).unwrap_or("clinic_state.json");
    let out_path = args.get(2).map(|s| s.as_str()).unwrap_or("daily_note.bmp");

    let state = fs::read_to_string(state_path)
        .ok()
        .and_then(|s| ClinicState::from_json(&s).ok())
        .unwrap_or_default();

    let ict = FixedOffset::east_opt(7 * 3600).expect("valid ICT offset");
    let now = Utc::now().with_timezone(&ict);
    let today = now.date_naive();
    let (target_base, is_next_day) = resolve_eink_display_date(today, now.hour(), &state);

    let items = calculate_appointments(target_base, &state, None);

    let mut canvas = Canvas::new();
    // Header bar (Red = Rajavithi Pink accent on 3-color E-Ink)
    canvas.fill_rect(0, 0, WIDTH, 40, Color::Red);
    canvas.draw_text(14, 12, "RJ.VAXCLINIC  DAILY TABLE", 2, Color::White);

    let tag = if is_next_day { "NEXT" } else { "TODAY" };
    let sub = format!(
        "BASE: {} ({})  MODE: {}",
        target_base.format("%Y-%m-%d"),
        tag,
        state.balance_mode.to_uppercase()
    );
    canvas.draw_text(14, 48, &sub, 1, Color::Black);
    canvas.draw_hline(12, 60, WIDTH - 24, Color::Black);

    let mut y = 68;
    let mut drew_occasional_divider = false;
    for item in items {
        if item.group == IntervalGroup::Occasional && !drew_occasional_divider {
            canvas.draw_dashed_hline(14, y, WIDTH - 28, Color::Red);
            y += 6;
            canvas.draw_text(14, y, "ADDITIONAL (LESS FREQUENT)", 1, Color::Red);
            y += 14;
            drew_occasional_divider = true;
        }
        let label_en = match item.id.as_str() {
            "fu1" => "FU1 (3-5D) ",
            "fu2" => "FU2 (10-14)",
            "1m" => "1 MONTH    ",
            "2m" => "2 MONTHS   ",
            "3m" => "3 MONTHS   ",
            "6m" => "6 MONTHS   ",
            "1y" => "1 YEAR     ",
            "d7" => "7 DAYS     ",
            "7m" => "7 MONTHS   ",
            _ => "OTHER      ",
        };
        let row_text = format!(
            "{} -> {} (+{}D)",
            label_en, item.target_date, item.shifted_days
        );
        let col = if item.group == IntervalGroup::Occasional {
            Color::Red
        } else {
            Color::Black
        };
        canvas.draw_text(14, y, &row_text, 1, col);
        y += 20;
    }

    canvas.draw_hline(12, HEIGHT - 22, WIDTH - 24, Color::Black);
    canvas.draw_text(
        14,
        HEIGHT - 15,
        "RAJAVITHI HOSPITAL  V3.2.0  REFRESH 15:00 ICT",
        1,
        Color::Red,
    );

    if let Some(parent) = Path::new(out_path).parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(out_path, canvas.to_bmp_bytes()).expect("Failed to write daily_note.bmp");
    println!(
        "Generated {} ({}x{}) for base date {} (ICT hour={})",
        out_path,
        WIDTH,
        HEIGHT,
        target_base,
        now.hour()
    );
}
