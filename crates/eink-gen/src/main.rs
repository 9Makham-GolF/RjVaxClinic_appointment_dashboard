#![forbid(unsafe_code)]
//! Pure-Rust Thai Sarabun generator for Waveshare 4.2" 3-Color E-Ink (400x300 BMP).
//! Engineered for razor-sharp 1-bit E-Ink legibility:
//! - Integer-aligned font sizes & line heights (eliminates subpixel blur)
//! - Sarabun SemiBold / Medium weights (keeps Thai loops open without clogging)
//! - Calibrated alpha threshold (148 dark-on-white / 132 white-on-red)
//! - Red accent frame strictly on Follow-Up rows (ติดตามครั้ง 1-2); all other rows crisp Black

use chrono::{FixedOffset, Timelike, Utc};
use cosmic_text::{
    Attrs, Buffer, Color as CtColor, Family, FontSystem, Metrics, Shaping, SwashCache, Weight,
};
use rjvax_core::{
    calculate_appointments, format_thai_date, resolve_eink_display_date, ClinicState,
    IntervalGroup,
};
use std::env;
use std::fs;
use std::path::Path;

const WIDTH: usize = 400;
const HEIGHT: usize = 300;

#[derive(Clone, Copy)]
enum Ink {
    White,
    Black,
    Red,
}

impl Ink {
    fn bgr(self) -> [u8; 3] {
        match self {
            Ink::White => [255, 255, 255],
            Ink::Black => [0, 0, 0],
            Ink::Red => [0, 0, 215],
        }
    }
}

struct Canvas {
    pixels: Vec<Ink>,
}

impl Canvas {
    fn new() -> Self {
        Self {
            pixels: vec![Ink::White; WIDTH * HEIGHT],
        }
    }

    fn set(&mut self, x: i32, y: i32, ink: Ink) {
        if x >= 0 && y >= 0 && (x as usize) < WIDTH && (y as usize) < HEIGHT {
            self.pixels[y as usize * WIDTH + x as usize] = ink;
        }
    }

    fn fill_rect(&mut self, x0: usize, y0: usize, w: usize, h: usize, ink: Ink) {
        for y in y0..(y0 + h).min(HEIGHT) {
            for x in x0..(x0 + w).min(WIDTH) {
                self.pixels[y * WIDTH + x] = ink;
            }
        }
    }

    fn draw_hline(&mut self, x0: usize, y: usize, w: usize, ink: Ink) {
        if y < HEIGHT {
            for x in x0..(x0 + w).min(WIDTH) {
                self.pixels[y * WIDTH + x] = ink;
            }
        }
    }

    fn draw_dotted_hline(&mut self, x0: usize, y: usize, w: usize, ink: Ink) {
        if y < HEIGHT {
            let end = (x0 + w).min(WIDTH);
            let mut x = x0;
            while x < end {
                self.pixels[y * WIDTH + x] = ink;
                x += 4;
            }
        }
    }

    fn to_bmp_bytes(&self) -> Vec<u8> {
        let row_bytes = (WIDTH * 3 + 3) & !3;
        let pixel_size = row_bytes * HEIGHT;
        let file_size = 54 + pixel_size;
        let mut out = Vec::with_capacity(file_size);

        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(file_size as u32).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&54u32.to_le_bytes());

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
            out.resize(out.len() + pad, 0);
        }
        out
    }
}

#[derive(Clone, Copy)]
enum TextAlign {
    Left(i32),
    Center(i32),
    Right(i32),
}

#[allow(clippy::too_many_arguments)]
fn draw_sarabun(
    canvas: &mut Canvas,
    font_system: &mut FontSystem,
    swash_cache: &mut SwashCache,
    text: &str,
    font_size_px: u32,
    line_height_px: u32,
    y_top: i32,
    align: TextAlign,
    ink: Ink,
    weight: Weight,
    alpha_threshold: u8,
) {
    let mut buffer = Buffer::new(
        font_system,
        Metrics::new(font_size_px as f32, line_height_px as f32),
    );
    buffer.set_size(
        font_system,
        Some(WIDTH as f32),
        Some((line_height_px + 12) as f32),
    );

    let attrs = Attrs::new().family(Family::Name("Sarabun")).weight(weight);
    buffer.set_text(font_system, text, attrs, Shaping::Advanced);
    buffer.shape_until_scroll(font_system, false);

    let mut text_w = 0.0f32;
    for run in buffer.layout_runs() {
        text_w = text_w.max(run.line_w);
    }

    let x_origin = match align {
        TextAlign::Left(x) => x,
        TextAlign::Center(cx) => cx - (text_w / 2.0).round() as i32,
        TextAlign::Right(rx) => rx - text_w.round() as i32,
    };

    buffer.draw(
        font_system,
        swash_cache,
        CtColor::rgb(0, 0, 0),
        |gx, gy, w, h, color| {
            if color.a() >= alpha_threshold {
                for dy in 0..(h as i32) {
                    for dx in 0..(w as i32) {
                        canvas.set(x_origin + gx + dx, y_top + gy + dy, ink);
                    }
                }
            }
        },
    );
}

fn load_font_if_exists(font_system: &mut FontSystem, path: &str) {
    if let Ok(bytes) = fs::read(path) {
        font_system.db_mut().load_font_data(bytes);
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let state_path = args.get(1).map(|s| s.as_str()).unwrap_or("clinic_state.json");
    let out_path = args.get(2).map(|s| s.as_str()).unwrap_or("daily_note.bmp");
    let font_path = args
        .get(3)
        .map(|s| s.as_str())
        .unwrap_or("crates/eink-gen/fonts/Sarabun-Bold.ttf");

    let state = fs::read_to_string(state_path)
        .ok()
        .and_then(|s| ClinicState::from_json(&s).ok())
        .unwrap_or_default();

    let mut font_system = FontSystem::new();
    load_font_if_exists(&mut font_system, font_path);
    for variant in ["SemiBold", "Medium", "Regular"] {
        let alt = font_path.replace("Bold", variant);
        if alt != font_path {
            load_font_if_exists(&mut font_system, &alt);
        }
    }
    let mut swash_cache = SwashCache::new();

    let ict = FixedOffset::east_opt(7 * 3600).expect("valid ICT offset");
    let now = Utc::now().with_timezone(&ict);
    let today = now.date_naive();
    let (target_base, _) = resolve_eink_display_date(today, now.hour(), &state);

    let items = calculate_appointments(target_base, &state, None);

    let mut canvas = Canvas::new();

    // 1. Crisp Top Header Banner (y: 0..40): White Sarabun Bold 24px on Red
    let header_h = 40usize;
    canvas.fill_rect(0, 0, WIDTH, header_h, Ink::Red);

    let header_date = format_thai_date(target_base);
    draw_sarabun(
        &mut canvas,
        &mut font_system,
        &mut swash_cache,
        &header_date,
        24,
        32,
        4,
        TextAlign::Center((WIDTH / 2) as i32),
        Ink::White,
        Weight::BOLD,
        132,
    );

    // 2. Full-height 9-row table (y: 44..298) with clean breathing room around Follow-Up Red box
    //    Integer-snapped row Y positions (no Thai vowels touching horizontal dividers)
    let row_tops: [i32; 9] = [44, 71, 98, 125, 157, 185, 217, 244, 271];

    // Red-framed highlight strictly for Follow-Up rows (ติดตามครั้ง 1 & 2)
    canvas.fill_rect(6, 153, 5, 60, Ink::Red);
    canvas.draw_hline(6, 153, WIDTH - 12, Ink::Red);
    canvas.draw_hline(6, 212, WIDTH - 12, Ink::Red);

    for (idx, item) in items.iter().enumerate().take(9) {
        let y_row = row_tops[idx];
        let is_followup = item.group == IntervalGroup::FollowUp;
        let is_occasional = item.group == IntervalGroup::Occasional;

        if matches!(idx, 1 | 2 | 3 | 7 | 8) {
            canvas.draw_dotted_hline(12, (y_row - 1) as usize, WIDTH - 24, Ink::Black);
        } else if idx == 5 {
            canvas.draw_dotted_hline(18, (y_row - 1) as usize, WIDTH - 30, Ink::Red);
        }

        let text_ink = if is_followup { Ink::Red } else { Ink::Black };
        let left_x = if is_followup { 18 } else { 12 };
        let label_weight = if is_occasional {
            Weight::MEDIUM
        } else {
            Weight::SEMIBOLD
        };

        // Integer 20px Sarabun SemiBold/Medium + calibrated 148 threshold -> open loops, zero jagged halos
        draw_sarabun(
            &mut canvas,
            &mut font_system,
            &mut swash_cache,
            &item.label,
            20,
            26,
            y_row,
            TextAlign::Left(left_x),
            text_ink,
            label_weight,
            148,
        );

        draw_sarabun(
            &mut canvas,
            &mut font_system,
            &mut swash_cache,
            &item.thai_display,
            20,
            26,
            y_row,
            TextAlign::Right((WIDTH - 12) as i32),
            text_ink,
            Weight::SEMIBOLD,
            148,
        );
    }

    if let Some(parent) = Path::new(out_path).parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(out_path, canvas.to_bmp_bytes()).expect("Failed to write daily_note.bmp");
    println!(
        "Generated crisp Sarabun SemiBold E-Ink BMP {} ({}x{}) for {}",
        out_path, WIDTH, HEIGHT, header_date
    );
}
