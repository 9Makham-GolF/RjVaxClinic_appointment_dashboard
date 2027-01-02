#![forbid(unsafe_code)]
//! Pure-Rust Thai E-Ink generator for Waveshare 4.2" 3-Color E-Ink (400x300 BMP).
//! v4.6.2 Card-Grid Edition:
//! - Full-bleed top Red header with bold white Thai date (จ. 4 ม.ค. 70)
//! - 2x2 rounded card grid (1M/3M, 2M/6M) with medium-gray rounded labels & bold dates
//! - Follow-Up row (FU + 2 light-red halftone rounded pill cards)
//! - Occasional row (7D / 7M / 1Y in 3 light-gray halftone rounded cards)
//! - Sarabun ExtraBold for Thai dates + Arial Rounded MT Bold (or Rounded M+ 1c ExtraBold fallback)

use chrono::{FixedOffset, Timelike, Utc};
use cosmic_text::{
    Attrs, Buffer, Color as CtColor, Family, FontSystem, Metrics, Shaping, SwashCache, Weight,
};
use rjvax_core::{
    calculate_appointments, format_thai_date_short, resolve_eink_display_date, ClinicState,
};
use std::collections::HashSet;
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

#[derive(Clone, Copy)]
enum FillPattern {
    Solid(Ink),
    /// 25% ordered halftone dot pattern — renders as Light Red or Light Gray on 3-color E-Ink
    Halftone25(Ink),
    /// 50% checkerboard pattern — renders as Medium Gray on 3-color E-Ink (for 1M/2M/3M/6M labels)
    Checker50(Ink),
}

impl FillPattern {
    fn sample(self, x: usize, y: usize) -> Option<Ink> {
        match self {
            FillPattern::Solid(ink) => Some(ink),
            FillPattern::Halftone25(ink) => {
                if (x & 1) == 0 && (y & 1) == 0 {
                    Some(ink)
                } else {
                    Some(Ink::White)
                }
            }
            FillPattern::Checker50(ink) => {
                if ((x + y) & 1) == 0 {
                    Some(ink)
                } else {
                    None
                }
            }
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

    fn point_in_rounded_rect(
        px: i32,
        py: i32,
        x0: i32,
        y0: i32,
        w: i32,
        h: i32,
        r: i32,
    ) -> bool {
        if px < x0 || py < y0 || px >= x0 + w || py >= y0 + h {
            return false;
        }
        let max_r = (w / 2).min(h / 2).max(0);
        let r = r.clamp(0, max_r);
        if r == 0 {
            return true;
        }
        let x1 = x0 + w - 1;
        let y1 = y0 + h - 1;
        let cx = if px < x0 + r {
            x0 + r
        } else if px > x1 - r {
            x1 - r
        } else {
            return true;
        };
        let cy = if py < y0 + r {
            y0 + r
        } else if py > y1 - r {
            y1 - r
        } else {
            return true;
        };
        let dx = px - cx;
        let dy = py - cy;
        dx * dx + dy * dy <= r * r
    }

    fn fill_rounded_rect(
        &mut self,
        x0: i32,
        y0: i32,
        w: i32,
        h: i32,
        r: i32,
        pattern: FillPattern,
    ) {
        let y_start = y0.max(0);
        let y_end = (y0 + h).min(HEIGHT as i32);
        let x_start = x0.max(0);
        let x_end = (x0 + w).min(WIDTH as i32);
        for py in y_start..y_end {
            for px in x_start..x_end {
                if Self::point_in_rounded_rect(px, py, x0, y0, w, h, r) {
                    if let Some(ink) = pattern.sample(px as usize, py as usize) {
                        self.pixels[py as usize * WIDTH + px as usize] = ink;
                    }
                }
            }
        }
    }

    fn stroke_rounded_rect(&mut self, x0: i32, y0: i32, w: i32, h: i32, r: i32, ink: Ink) {
        let y_start = y0.max(0);
        let y_end = (y0 + h).min(HEIGHT as i32);
        let x_start = x0.max(0);
        let x_end = (x0 + w).min(WIDTH as i32);
        let inner_r = (r - 1).max(0);
        for py in y_start..y_end {
            for px in x_start..x_end {
                let in_outer = Self::point_in_rounded_rect(px, py, x0, y0, w, h, r);
                let in_inner =
                    Self::point_in_rounded_rect(px, py, x0 + 1, y0 + 1, w - 2, h - 2, inner_r);
                if in_outer && !in_inner {
                    self.pixels[py as usize * WIDTH + px as usize] = ink;
                }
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

struct LoadedFont {
    family: String,
    weight: Weight,
}

fn load_font_meta(font_system: &mut FontSystem, path: &str) -> Option<LoadedFont> {
    let bytes = fs::read(path).ok()?;
    let before: HashSet<_> = font_system.db().faces().map(|f| f.id).collect();
    font_system.db_mut().load_font_data(bytes);
    for face in font_system.db().faces() {
        if !before.contains(&face.id) {
            if let Some((family, _)) = face.families.first() {
                return Some(LoadedFont {
                    family: family.clone(),
                    weight: face.weight,
                });
            }
        }
    }
    None
}

fn strip_thai_weekday(short_date: &str) -> &str {
    short_date
        .split_once(' ')
        .map(|(_, rest)| rest)
        .unwrap_or(short_date)
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
    canvas: &mut Canvas,
    font_system: &mut FontSystem,
    swash_cache: &mut SwashCache,
    font: &LoadedFont,
    text: &str,
    font_size_px: u32,
    line_height_px: u32,
    y_top: i32,
    align: TextAlign,
    pattern: FillPattern,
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
        Some((line_height_px + 16) as f32),
    );

    let attrs = Attrs::new()
        .family(Family::Name(&font.family))
        .weight(font.weight);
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
        if px >= 0 && py >= 0 {
            if let Some(ink) = pattern.sample(px as usize, py as usize) {
                canvas.set(px, py, ink);
            }
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let state_path = args.get(1).map(String::as_str).unwrap_or("clinic_state.json");
    let out_path = args.get(2).map(String::as_str).unwrap_or("daily_note.bmp");
    let thai_font_arg = args
        .get(3)
        .map(String::as_str)
        .unwrap_or("crates/eink-gen/fonts/Sarabun-ExtraBold.ttf");
    let rounded_font_arg = args.get(4).map(String::as_str);

    let state = fs::read_to_string(state_path)
        .ok()
        .and_then(|s| ClinicState::from_json(&s).ok())
        .unwrap_or_default();

    let mut font_system = FontSystem::new();

    // 1. Primary Thai font: Sarabun ExtraBold (fallback Sarabun Bold)
    let thai_font = load_font_meta(&mut font_system, thai_font_arg)
        .or_else(|| load_font_meta(&mut font_system, "crates/eink-gen/fonts/Sarabun-ExtraBold.ttf"))
        .or_else(|| load_font_meta(&mut font_system, "crates/eink-gen/fonts/Sarabun-Bold.ttf"))
        .unwrap_or(LoadedFont {
            family: "Sarabun".to_string(),
            weight: Weight::EXTRA_BOLD,
        });

    // 2. Rounded Bold Latin/Digit font: Arial Rounded MT Bold if supplied locally,
    //    otherwise Rounded M+ 1c ExtraBold (OFL geometric rounded bold)
    let mut rounded_candidates: Vec<&str> = Vec::new();
    if let Some(arg) = rounded_font_arg {
        rounded_candidates.push(arg);
    }
    rounded_candidates.extend_from_slice(&[
        "crates/eink-gen/fonts/ARLRDBD.TTF",
        "crates/eink-gen/fonts/ArialRoundedMTBold.ttf",
        "crates/eink-gen/fonts/RoundedMplus1c-ExtraBold.ttf",
    ]);

    let mut rounded_font = None;
    for path in rounded_candidates {
        if let Some(meta) = load_font_meta(&mut font_system, path) {
            rounded_font = Some(meta);
            break;
        }
    }
    let rounded_font = rounded_font.unwrap_or(LoadedFont {
        family: thai_font.family.clone(),
        weight: thai_font.weight,
    });

    let mut swash_cache = SwashCache::new();

    let ict = FixedOffset::east_opt(7 * 3600).expect("valid ICT offset");
    let now = Utc::now().with_timezone(&ict);
    let today = now.date_naive();
    let (target_base, _) = resolve_eink_display_date(today, now.hour(), &state);

    let items = calculate_appointments(target_base, &state, None);
    let mut canvas = Canvas::new();

    // =========================================================================
    // 1. Full-Bleed Top Red Header (x: 0..400, y: 0..52)
    // =========================================================================
    canvas.fill_rect(0, 0, WIDTH, 52, Ink::Red);

    let header_date = format_thai_date_short(target_base);
    draw_text(
        &mut canvas,
        &mut font_system,
        &mut swash_cache,
        &thai_font,
        &header_date,
        32,
        40,
        7,
        TextAlign::Center((WIDTH / 2) as i32),
        FillPattern::Solid(Ink::White),
        120,
        false,
    );

    // =========================================================================
    // 2. Standard 2x2 Rounded Card Grid (1M | 3M  /  2M | 6M)
    //    items order: 0=1M, 1=2M, 2=3M, 3=6M
    // =========================================================================
    let grid_cards: [(usize, &str, i32, i32); 4] = [
        (0, "1M", 12, 60),
        (2, "3M", 204, 60),
        (1, "2M", 12, 120),
        (3, "6M", 204, 120),
    ];

    for (idx, tag, cx, cy) in grid_cards {
        let cw = 184;
        let ch = 52;
        canvas.fill_rounded_rect(cx, cy, cw, ch, 10, FillPattern::Solid(Ink::White));
        canvas.stroke_rounded_rect(cx, cy, cw, ch, 10, Ink::Black);

        draw_text(
            &mut canvas,
            &mut font_system,
            &mut swash_cache,
            &rounded_font,
            tag,
            30,
            38,
            cy + 7,
            TextAlign::Left(cx + 8),
            FillPattern::Checker50(Ink::Black),
            118,
            false,
        );

        if let Some(item) = items.get(idx) {
            let date_txt = strip_thai_weekday(&item.thai_short);
            draw_text(
                &mut canvas,
                &mut font_system,
                &mut swash_cache,
                &thai_font,
                date_txt,
                23,
                30,
                cy + 11,
                TextAlign::Right(cx + cw - 9),
                FillPattern::Solid(Ink::Black),
                132,
                false,
            );
        }
    }

    // =========================================================================
    // 3. Follow-Up Row: "FU" + 2 Light-Red Halftone Rounded Pill Cards
    //    items order: 4=ติดตามครั้ง 1, 5=ติดตามครั้ง 2
    // =========================================================================
    draw_text(
        &mut canvas,
        &mut font_system,
        &mut swash_cache,
        &rounded_font,
        "FU",
        40,
        46,
        184,
        TextAlign::Left(12),
        FillPattern::Solid(Ink::Black),
        125,
        false,
    );

    let fu_cards: [(usize, i32); 2] = [(4, 76), (5, 236)];
    for (idx, fx) in fu_cards {
        let fw = 152;
        let fh = 52;
        let fy = 180;
        canvas.fill_rounded_rect(fx, fy, fw, fh, 10, FillPattern::Halftone25(Ink::Red));

        if let Some(item) = items.get(idx) {
            let date_txt = strip_thai_weekday(&item.thai_short);
            draw_text(
                &mut canvas,
                &mut font_system,
                &mut swash_cache,
                &thai_font,
                date_txt,
                25,
                32,
                fy + 10,
                TextAlign::Center(fx + fw / 2),
                FillPattern::Solid(Ink::Black),
                132,
                true,
            );
        }
    }

    // =========================================================================
    // 4. Occasional Row: 3 Light-Gray Halftone Rounded Cards (7D | 7M | 1Y)
    //    items order: 6=7 วัน, 7=7 เดือน, 8=1 ปี
    // =========================================================================
    let occ_cards: [(usize, &str, i32); 3] = [(6, "7D", 12), (7, "7M", 140), (8, "1Y", 268)];
    for (idx, tag, ox) in occ_cards {
        let ow = 120;
        let oh = 52;
        let oy = 240;
        canvas.fill_rounded_rect(ox, oy, ow, oh, 10, FillPattern::Halftone25(Ink::Black));

        draw_text(
            &mut canvas,
            &mut font_system,
            &mut swash_cache,
            &rounded_font,
            tag,
            18,
            22,
            oy + 3,
            TextAlign::Left(ox + 7),
            FillPattern::Solid(Ink::Black),
            130,
            true,
        );

        if let Some(item) = items.get(idx) {
            let date_txt = strip_thai_weekday(&item.thai_short);
            draw_text(
                &mut canvas,
                &mut font_system,
                &mut swash_cache,
                &thai_font,
                date_txt,
                20,
                26,
                oy + 23,
                TextAlign::Right(ox + ow - 6),
                FillPattern::Solid(Ink::Black),
                132,
                true,
            );
        }
    }

    if let Some(parent) = Path::new(out_path).parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(out_path, canvas.to_bmp_bytes()).expect("Failed to write daily_note.bmp");
    println!(
        "Generated 3-color card-grid E-Ink BMP {} ({}x{}) using Thai='{}' + Rounded='{}' for {}",
        out_path, WIDTH, HEIGHT, thai_font.family, rounded_font.family, header_date
    );
}
