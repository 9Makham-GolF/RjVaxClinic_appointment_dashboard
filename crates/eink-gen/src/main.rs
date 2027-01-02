#![forbid(unsafe_code)]
//! Pure-Rust Thai E-Ink generator for Waveshare 4.2" 3-Color E-Ink (400x300 BMP).
//! v4.6.1 Full-Bleed Halftone & Compact Typography Edition:
//! - Full-bleed top Red header & edge-to-edge Light Red / Light Gray halftone bands
//! - Safe text inset on all 4 sides (14px L/R, 10px T/B) so case bezels never clip text
//! - Compact labels (1M/2M/3M/6M, ติดตาม 1/2, 7D/7M/1Y) & 2-digit Thai year (70)
//! - IBM Plex Sans Thai (22px header / 20px rows) with 1px white halo over halftone bands

use chrono::{FixedOffset, Timelike, Utc};
use cosmic_text::{
    Attrs, Buffer, Color as CtColor, Family, FontSystem, Metrics, Shaping, SwashCache, Weight,
};
use rjvax_core::{
    calculate_appointments, format_thai_date_short, resolve_eink_display_date, ClinicState,
    IntervalGroup,
};
use std::env;
use std::fs;
use std::path::Path;

const WIDTH: usize = 400;
const HEIGHT: usize = 300;
const TEXT_PAD_X: i32 = 14;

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

    /// Ordered diamond halftone stipple (~12.5% ink density) for true 3-color E-Ink
    /// Light Red and Light Gray shading — decoded pixel-for-pixel by ESP32-S3 BMP firmware.
    fn fill_stipple(&mut self, x0: usize, y0: usize, w: usize, h: usize, ink: Ink) {
        for y in y0..(y0 + h).min(HEIGHT) {
            for x in x0..(x0 + w).min(WIDTH) {
                if (x % 4 == 0 && y % 4 == 0) || (x % 4 == 2 && y % 4 == 2) {
                    self.pixels[y * WIDTH + x] = ink;
                }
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

fn short_eink_label(label: &str) -> String {
    match label {
        "1 เดือน" => "1M".to_string(),
        "2 เดือน" => "2M".to_string(),
        "3 เดือน" => "3M".to_string(),
        "6 เดือน" => "6M".to_string(),
        "ติดตามครั้ง 1" => "ติดตาม 1".to_string(),
        "ติดตามครั้ง 2" => "ติดตาม 2".to_string(),
        "7 วัน" => "7D".to_string(),
        "7 เดือน" => "7M".to_string(),
        "1 ปี" => "1Y".to_string(),
        other => other
            .replace(" วัน", "D")
            .replace(" เดือน", "M")
            .replace(" ปี", "Y")
            .replace("ติดตามครั้ง ", "ติดตาม "),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
    canvas: &mut Canvas,
    font_system: &mut FontSystem,
    swash_cache: &mut SwashCache,
    family_name: &str,
    text: &str,
    font_size_px: u32,
    line_height_px: u32,
    y_top: i32,
    align: TextAlign,
    ink: Ink,
    weight: Weight,
    alpha_threshold: u8,
    white_halo: bool,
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

    let attrs = Attrs::new()
        .family(Family::Name(family_name))
        .weight(weight);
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

    let mut pts: Vec<(i32, i32)> = Vec::new();
    buffer.draw(
        font_system,
        swash_cache,
        CtColor::rgb(0, 0, 0),
        |gx, gy, w, h, color| {
            if color.a() >= alpha_threshold {
                for dy in 0..(h as i32) {
                    for dx in 0..(w as i32) {
                        pts.push((x_origin + gx + dx, y_top + gy + dy));
                    }
                }
            }
        },
    );

    // Optional 1px white knockout halo keeps text crisp over Light Red / Light Gray stipple
    if white_halo {
        for &(px, py) in &pts {
            for oy in -1..=1 {
                for ox in -1..=1 {
                    if ox != 0 || oy != 0 {
                        canvas.set(px + ox, py + oy, Ink::White);
                    }
                }
            }
        }
    }

    for &(px, py) in &pts {
        canvas.set(px, py, ink);
    }
}

fn load_font_if_exists(font_system: &mut FontSystem, path: &str) -> bool {
    if let Ok(bytes) = fs::read(path) {
        font_system.db_mut().load_font_data(bytes);
        true
    } else {
        false
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let state_path = args.get(1).map(|s| s.as_str()).unwrap_or("clinic_state.json");
    let out_path = args.get(2).map(|s| s.as_str()).unwrap_or("daily_note.bmp");
    let font_path = args
        .get(3)
        .map(|s| s.as_str())
        .unwrap_or("crates/eink-gen/fonts/IBMPlexSansThai-Bold.ttf");

    let state = fs::read_to_string(state_path)
        .ok()
        .and_then(|s| ClinicState::from_json(&s).ok())
        .unwrap_or_default();

    let mut font_system = FontSystem::new();
    let loaded_primary = load_font_if_exists(&mut font_system, font_path);
    for variant in ["SemiBold", "Medium", "Regular"] {
        let alt = font_path.replace("Bold", variant);
        if alt != font_path {
            load_font_if_exists(&mut font_system, &alt);
        }
    }

    let family_name = if loaded_primary && font_path.contains("IBMPlexSansThai") {
        "IBM Plex Sans Thai"
    } else {
        if !loaded_primary {
            load_font_if_exists(&mut font_system, "crates/eink-gen/fonts/Sarabun-Bold.ttf");
            load_font_if_exists(&mut font_system, "crates/eink-gen/fonts/Sarabun-SemiBold.ttf");
        }
        "Sarabun"
    };

    let mut swash_cache = SwashCache::new();

    let ict = FixedOffset::east_opt(7 * 3600).expect("valid ICT offset");
    let now = Utc::now().with_timezone(&ict);
    let today = now.date_naive();
    let (target_base, _) = resolve_eink_display_date(today, now.hour(), &state);

    let items = calculate_appointments(target_base, &state, None);

    let mut canvas = Canvas::new();

    // 1. Full-Bleed Top Red Header (x: 0..400, y: 0..44) with safe 10px top text clearance
    canvas.fill_rect(0, 0, WIDTH, 44, Ink::Red);

    let header_date = format_thai_date_short(target_base);
    draw_text(
        &mut canvas,
        &mut font_system,
        &mut swash_cache,
        family_name,
        &header_date,
        22,
        28,
        10,
        TextAlign::Center((WIDTH / 2) as i32),
        Ink::White,
        Weight::BOLD,
        126,
        false,
    );

    // 2. Full-Width Color Bands (x: 0..400)
    //    - Group 1 (1M, 2M, 3M, 6M): Clean White (y: 44..148)
    //    - Group 2 (ติดตาม 1, ติดตาม 2): Full-width Light Red stipple (y: 148..206)
    //    - Group 3 (7D, 7M, 1Y): Full-width Light Gray stipple to bottom (y: 206..300)
    canvas.fill_stipple(0, 148, WIDTH, 58, Ink::Red);
    canvas.draw_hline(0, 148, WIDTH, Ink::Red);
    canvas.draw_hline(0, 205, WIDTH, Ink::Red);

    canvas.fill_stipple(0, 206, WIDTH, HEIGHT - 206, Ink::Black);
    canvas.draw_hline(0, 206, WIDTH, Ink::Black);

    // 3. 9-Row Schedule with 14px L/R and 10px Bottom safe bezel clearance for text
    let row_tops: [i32; 9] = [46, 72, 98, 124, 151, 179, 210, 237, 264];

    for (idx, item) in items.iter().enumerate().take(9) {
        let y_row = row_tops[idx];
        let is_followup = item.group == IntervalGroup::FollowUp;
        let is_occasional = item.group == IntervalGroup::Occasional;

        if matches!(idx, 1 | 2 | 3 | 7 | 8) {
            canvas.draw_dotted_hline(TEXT_PAD_X as usize, (y_row - 1) as usize, WIDTH - (TEXT_PAD_X as usize * 2), Ink::Black);
        } else if idx == 5 {
            canvas.draw_dotted_hline(TEXT_PAD_X as usize, (y_row - 1) as usize, WIDTH - (TEXT_PAD_X as usize * 2), Ink::Red);
        }

        let label = short_eink_label(&item.label);
        let text_ink = if is_followup { Ink::Red } else { Ink::Black };
        let use_halo = is_followup || is_occasional;
        let label_weight = if is_followup { Weight::BOLD } else { Weight::SEMIBOLD };
        let date_weight = if is_followup { Weight::BOLD } else { Weight::SEMIBOLD };

        draw_text(
            &mut canvas,
            &mut font_system,
            &mut swash_cache,
            family_name,
            &label,
            20,
            26,
            y_row,
            TextAlign::Left(TEXT_PAD_X),
            text_ink,
            label_weight,
            142,
            use_halo,
        );

        draw_text(
            &mut canvas,
            &mut font_system,
            &mut swash_cache,
            family_name,
            &item.thai_short,
            20,
            26,
            y_row,
            TextAlign::Right(WIDTH as i32 - TEXT_PAD_X),
            text_ink,
            date_weight,
            142,
            use_halo,
        );
    }

    if let Some(parent) = Path::new(out_path).parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(out_path, canvas.to_bmp_bytes()).expect("Failed to write daily_note.bmp");
    println!(
        "Generated full-bleed halftone {} E-Ink BMP {} ({}x{}) for {}",
        family_name, out_path, WIDTH, HEIGHT, header_date
    );
}
