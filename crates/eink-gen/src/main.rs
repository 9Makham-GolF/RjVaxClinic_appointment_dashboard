#![forbid(unsafe_code)]
//! Pure-Rust Thai E-Ink generator for Waveshare 4.2" 3-Color E-Ink (400x300 BMP).
//! v4.6.0 Bezel-Safe & Loopless Typography Edition:
//! - 4-side safe bezel margin (10px left/right, 8px top/bottom) so plastic/3D cases never clip UI
//! - Loopless IBM Plex Sans Thai (Bold / SemiBold / Medium) for razor-sharp 1-bit E-Ink legibility
//! - Rounded Red header banner + framed Red Follow-Up highlight box + subtle Group-3 accent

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

// Safe bezel margins for 3D-printed / plastic Waveshare 4.2" enclosures
const MARGIN_X: usize = 10;
const MARGIN_Y: usize = 8;
const INNER_W: usize = WIDTH - MARGIN_X * 2; // 380px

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

    /// Draws a crisp integer rounded rectangle (radius 4px) for modern E-Ink polish.
    fn fill_rounded_rect(&mut self, x0: usize, y0: usize, w: usize, h: usize, r: usize, ink: Ink) {
        let r = r.min(w / 2).min(h / 2);
        for dy in 0..h {
            let inset = if dy < r {
                let d = r - dy;
                (r as f32 - ((r * r - d * d) as f32).sqrt()).ceil() as usize
            } else if dy >= h - r {
                let d = dy - (h - r) + 1;
                (r as f32 - ((r * r - d * d) as f32).sqrt()).ceil() as usize
            } else {
                0
            };
            let start_x = x0 + inset;
            let end_x = (x0 + w).saturating_sub(inset).min(WIDTH);
            let py = y0 + dy;
            if py < HEIGHT {
                for x in start_x..end_x {
                    self.pixels[py * WIDTH + x] = ink;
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

    fn draw_vline(&mut self, x: usize, y0: usize, h: usize, ink: Ink) {
        if x < WIDTH {
            for y in y0..(y0 + h).min(HEIGHT) {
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
        // Fallback to Sarabun if IBM Plex Sans Thai is not supplied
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

    // 1. Bezel-Safe Rounded Red Header Pill (x: 10..390, y: 8..44, h: 36px)
    let header_h = 36usize;
    canvas.fill_rounded_rect(MARGIN_X, MARGIN_Y, INNER_W, header_h, 5, Ink::Red);

    let header_date = format_thai_date(target_base);
    draw_text(
        &mut canvas,
        &mut font_system,
        &mut swash_cache,
        family_name,
        &header_date,
        21,
        28,
        (MARGIN_Y + 4) as i32,
        TextAlign::Center((WIDTH / 2) as i32),
        Ink::White,
        Weight::BOLD,
        128,
    );

    // 2. Bezel-Safe 9-Row Schedule (y: 49..292, leaving 8px bottom margin & 10px L/R margin)
    //    Row pitch: 25px for Group 1 & 3, 27px inside Red Follow-Up highlight box
    let row_tops: [i32; 9] = [50, 75, 100, 125, 156, 183, 214, 239, 264];

    // Framed Red highlight box strictly for Follow-Up rows (ติดตามครั้ง 1 & 2)
    let fu_y = 152usize;
    let fu_h = 58usize;
    canvas.fill_rect(MARGIN_X, fu_y, 5, fu_h, Ink::Red);
    canvas.draw_hline(MARGIN_X, fu_y, INNER_W, Ink::Red);
    canvas.draw_hline(MARGIN_X, fu_y + fu_h - 1, INNER_W, Ink::Red);
    canvas.draw_vline(MARGIN_X + INNER_W - 1, fu_y, fu_h, Ink::Red);

    // Subtle crisp Black left accent bar for Group 3 (7 วัน / 7 เดือน / 1 ปี)
    canvas.fill_rect(MARGIN_X, 214, 3, 75, Ink::Black);

    for (idx, item) in items.iter().enumerate().take(9) {
        let y_row = row_tops[idx];
        let is_followup = item.group == IntervalGroup::FollowUp;
        let is_occasional = item.group == IntervalGroup::Occasional;

        if matches!(idx, 1 | 2 | 3 | 7 | 8) {
            let line_x = if is_occasional { MARGIN_X + 8 } else { MARGIN_X + 4 };
            let line_w = INNER_W.saturating_sub(if is_occasional { 12 } else { 8 });
            canvas.draw_dotted_hline(line_x, (y_row - 1) as usize, line_w, Ink::Black);
        } else if idx == 5 {
            canvas.draw_dotted_hline(MARGIN_X + 10, (y_row - 1) as usize, INNER_W - 18, Ink::Red);
        }

        let text_ink = if is_followup { Ink::Red } else { Ink::Black };
        let left_x = if is_followup {
            (MARGIN_X + 11) as i32
        } else if is_occasional {
            (MARGIN_X + 9) as i32
        } else {
            (MARGIN_X + 5) as i32
        };
        let right_x = (WIDTH - MARGIN_X - 6) as i32;

        let (font_px, line_px, label_w, date_w) = if is_followup {
            (19u32, 25u32, Weight::BOLD, Weight::BOLD)
        } else if is_occasional {
            (18u32, 24u32, Weight::MEDIUM, Weight::SEMIBOLD)
        } else {
            (18u32, 24u32, Weight::SEMIBOLD, Weight::SEMIBOLD)
        };

        draw_text(
            &mut canvas,
            &mut font_system,
            &mut swash_cache,
            family_name,
            &item.label,
            font_px,
            line_px,
            y_row,
            TextAlign::Left(left_x),
            text_ink,
            label_w,
            142,
        );

        draw_text(
            &mut canvas,
            &mut font_system,
            &mut swash_cache,
            family_name,
            &item.thai_display,
            font_px,
            line_px,
            y_row,
            TextAlign::Right(right_x),
            text_ink,
            date_w,
            142,
        );
    }

    if let Some(parent) = Path::new(out_path).parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(out_path, canvas.to_bmp_bytes()).expect("Failed to write daily_note.bmp");
    println!(
        "Generated bezel-safe {} E-Ink BMP {} ({}x{}) for {}",
        family_name, out_path, WIDTH, HEIGHT, header_date
    );
}
