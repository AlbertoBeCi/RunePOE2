use crate::ocr::{self, OcrLine};
use crate::temple_solver::{
    solve_fastest_to_atziri, RoomCard, TemplePlan, TempleTile, TileKind, DIR_ALL, DIR_NE, DIR_NW,
    DIR_SE, DIR_SW,
};
use std::path::Path;
use strsim::jaro_winkler;
use windows::core::HSTRING;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform};
use windows::Storage::{FileAccessMode, StorageFile};

pub fn is_temple_console(lines: &[OcrLine]) -> bool {
    for l in lines {
        let lower = l.text.to_lowercase();
        if lower.contains("temple console")
            || lower.contains("place a room")
            || lower.contains("room cards")
            || jaro_winkler(&lower, "temple console") >= 0.80
        {
            return true;
        }
    }
    false
}

fn px_rgb(bgra: &[u8], w: u32, h: u32, x: i32, y: i32) -> (u8, u8, u8) {
    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
        return (0, 0, 0);
    }
    let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
    (bgra[idx + 2], bgra[idx + 1], bgra[idx])
}

fn is_warm_gold(r: u8, g: u8, b: u8) -> bool {
    r > 65 && g > 50 && r.saturating_sub(b) > 22
}

fn is_silver(r: u8, g: u8, b: u8) -> bool {
    r > 105 && g > 105 && b > 105 && r.abs_diff(b) < 28
}

fn count_gold_box(bgra: &[u8], w: u32, h: u32, cx: i32, cy: i32, rad: i32, step: i32) -> u32 {
    let mut cnt = 0u32;
    let mut dy = -rad;
    while dy <= rad {
        let mut dx = -rad;
        while dx <= rad {
            let (r, g, b) = px_rgb(bgra, w, h, cx + dx, cy + dy);
            if is_warm_gold(r, g, b) {
                cnt += 1;
            }
            dx += step;
        }
        dy += step;
    }
    cnt
}

fn count_silver_box(bgra: &[u8], w: u32, h: u32, cx: i32, cy: i32, rad: i32, step: i32) -> u32 {
    let mut cnt = 0u32;
    let mut dy = -rad;
    while dy <= rad {
        let mut dx = -rad;
        while dx <= rad {
            let (r, g, b) = px_rgb(bgra, w, h, cx + dx, cy + dy);
            if is_silver(r, g, b) {
                cnt += 1;
            }
            dx += step;
        }
        dy += step;
    }
    cnt
}

fn refine_atziri_center(bgra: &[u8], w: u32, h: u32) -> (i32, i32) {
    let wf = w as f32;
    let hf = h as f32;
    let x_start = (wf * 0.45) as i32;
    let x_end = (wf * 0.92) as i32;
    let y_start = (hf * 0.15) as i32;
    let y_end = (hf * 0.36) as i32;

    let mut best_x = 0i32;
    let mut best_y = 0i32;
    let mut best_score = 0u32;

    let mut y = y_start;
    while y <= y_end {
        let mut x = x_start;
        while x <= x_end {
            let score = count_silver_box(bgra, w, h, x, y, 16, 2);
            if score > best_score {
                best_score = score;
                best_x = x;
                best_y = y;
            }
            x += 8;
        }
        y += 8;
    }

    if best_score >= 12 {
        let mut sum_x = 0i64;
        let mut sum_y = 0i64;
        let mut count = 0i64;
        let mut dy = -26;
        while dy <= 26 {
            let mut dx = -26;
            while dx <= 26 {
                let (r, g, b) = px_rgb(bgra, w, h, best_x + dx, best_y + dy);
                if r > 120 && g > 120 && b > 120 && r.abs_diff(b) < 25 {
                    sum_x += (best_x + dx) as i64;
                    sum_y += (best_y + dy) as i64;
                    count += 1;
                }
                dx += 2;
            }
            dy += 2;
        }
        if count >= 8 {
            return ((sum_x / count) as i32, (sum_y / count) as i32);
        }
    }

    ((wf * 0.5 + 0.5595 * hf).round() as i32, (0.2753 * hf).round() as i32)
}

pub fn analyze_temple_bgra(
    bgra: &[u8],
    width: u32,
    height: u32,
    ocr_lines: &[OcrLine],
) -> Option<TemplePlan> {
    if width < 640 || height < 400 {
        return None;
    }
    let hf = height as f32;
    let sx = 0.04906 * hf;
    let sy = 0.04193 * hf;
    let (atziri_x, atziri_y) = refine_atziri_center(bgra, width, height);

    let mut grid = [[TempleTile::default(); 9]; 9];
    for u in 0..9usize {
        for v in 0..9usize {
            let cx = (atziri_x as f32 + ((u as f32) - 9.0) * sx - ((v as f32) - 4.0) * sx)
                .round() as i32;
            let cy = (atziri_y as f32 - ((u as f32) - 9.0) * sy - ((v as f32) - 4.0) * sy)
                .round() as i32;

            let rad = (0.014 * hf).round().max(10.0) as i32;
            let gold = count_gold_box(bgra, width, height, cx, cy, rad, 2);
            let sil = count_silver_box(bgra, width, height, cx, cy, rad - 2, 2);

            let edge_r = (0.0055 * hf).round().max(4.0) as i32;
            let ne = count_gold_box(
                bgra,
                width,
                height,
                (cx as f32 + 0.45 * sx) as i32,
                (cy as f32 - 0.45 * sy) as i32,
                edge_r,
                2,
            );
            let sw = count_gold_box(
                bgra,
                width,
                height,
                (cx as f32 - 0.45 * sx) as i32,
                (cy as f32 + 0.45 * sy) as i32,
                edge_r,
                2,
            );
            let nw = count_gold_box(
                bgra,
                width,
                height,
                (cx as f32 - 0.45 * sx) as i32,
                (cy as f32 - 0.45 * sy) as i32,
                edge_r,
                2,
            );
            let se = count_gold_box(
                bgra,
                width,
                height,
                (cx as f32 + 0.45 * sx) as i32,
                (cy as f32 + 0.45 * sy) as i32,
                edge_r,
                2,
            );

            let mut doors = 0u8;
            if ne >= 4 {
                doors |= DIR_NE;
            }
            if sw >= 4 {
                doors |= DIR_SW;
            }
            if nw >= 4 {
                doors |= DIR_NW;
            }
            if se >= 4 {
                doors |= DIR_SE;
            }

            let kind = if u == 0 && v == 4 {
                TileKind::Occupied
            } else if sil >= 12 && gold < 15 && u >= 2 {
                TileKind::Architect
            } else if gold >= 12 || doors != 0 {
                TileKind::Occupied
            } else {
                TileKind::Empty
            };

            grid[u][v] = TempleTile {
                kind,
                doors,
                screen_x: cx,
                screen_y: cy,
            };
        }
    }

    // Detect up to 6 Room Cards on the left side
    let card_cx = (0.263 * hf).round() as i32;
    let mut cards = Vec::new();
    for slot in 0..6usize {
        let card_cy = ((0.2284 + (slot as f32) * 0.1021) * hf).round() as i32;
        let border_gold = count_gold_box(bgra, width, height, card_cx, card_cy, 22, 3);
        if border_gold < 8 {
            continue;
        }

        // Find OCR label nearest to this card slot on the left panel
        let mut best_name = String::new();
        let mut best_dist = i32::MAX;
        let max_x = (0.30 * hf) as i32;
        let max_dy = (0.045 * hf) as i32;
        for l in ocr_lines {
            if l.x > max_x {
                continue;
            }
            let lower = l.text.trim().to_lowercase();
            if lower.contains("room cards") || lower.contains("life") || lower.contains("shield") {
                continue;
            }
            let d = (l.y + l.height / 2 - card_cy).abs();
            if d < max_dy && d < best_dist {
                best_dist = d;
                best_name = l.text.trim().to_string();
            }
        }
        if best_name.is_empty() {
            best_name = format!("Room {}", slot + 1);
        }

        let is_path = best_name.to_lowercase().contains("path");
        let doors = if is_path {
            let off_x = (0.0125 * hf).round() as i32;
            let off_y = (0.0107 * hf).round() as i32;
            let d_ne = count_gold_box(bgra, width, height, card_cx + off_x, card_cy - off_y, 5, 1);
            let d_sw = count_gold_box(bgra, width, height, card_cx - off_x, card_cy + off_y, 5, 1);
            let d_nw = count_gold_box(bgra, width, height, card_cx - off_x, card_cy - off_y, 5, 1);
            let d_se = count_gold_box(bgra, width, height, card_cx + off_x, card_cy + off_y, 5, 1);
            let mut m = 0u8;
            if d_ne >= 6 {
                m |= DIR_NE;
            }
            if d_sw >= 6 {
                m |= DIR_SW;
            }
            if d_nw >= 6 {
                m |= DIR_NW;
            }
            if d_se >= 6 {
                m |= DIR_SE;
            }
            if m == 0 {
                DIR_ALL
            } else {
                m
            }
        } else {
            DIR_ALL
        };

        cards.push(RoomCard {
            slot,
            name: best_name,
            is_path,
            doors,
            screen_x: card_cx,
            screen_y: card_cy,
        });
    }

    Some(solve_fastest_to_atziri(&grid, &cards, (atziri_x, atziri_y)))
}

pub fn analyze_temple_file(path: &Path) -> Result<TemplePlan, String> {
    ocr::init_winrt();
    let abs = std::fs::canonicalize(path)
        .map_err(|e| format!("Invalid image path {}: {e}", path.display()))?;
    let abs_str = abs.to_string_lossy();
    let clean = abs_str.strip_prefix(r"\\?\").unwrap_or(&abs_str);

    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(clean))
        .map_err(|e| format!("GetFileFromPathAsync: {e}"))?
        .get()
        .map_err(|e| format!("GetFileFromPathAsync wait: {e}"))?;
    let stream = file
        .OpenAsync(FileAccessMode::Read)
        .map_err(|e| format!("OpenAsync: {e}"))?
        .get()
        .map_err(|e| format!("OpenAsync wait: {e}"))?;
    let decoder = BitmapDecoder::CreateAsync(&stream)
        .map_err(|e| format!("BitmapDecoder: {e}"))?
        .get()
        .map_err(|e| format!("BitmapDecoder wait: {e}"))?;

    let width = decoder.PixelWidth().unwrap_or(0);
    let height = decoder.PixelHeight().unwrap_or(0);
    let transform = BitmapTransform::new().map_err(|e| format!("BitmapTransform: {e}"))?;
    let pixel_data = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Ignore,
            &transform,
            windows::Graphics::Imaging::ExifOrientationMode::IgnoreExifOrientation,
            windows::Graphics::Imaging::ColorManagementMode::DoNotColorManage,
        )
        .map_err(|e| format!("GetPixelDataTransformedAsync: {e}"))?
        .get()
        .map_err(|e| format!("GetPixelData wait: {e}"))?;

    let raw = pixel_data
        .DetachPixelData()
        .map_err(|e| format!("DetachPixelData: {e}"))?;
    let bgra = raw.as_slice();
    let ocr_lines = ocr::ocr_from_bgra(bgra, width, height)?;

    analyze_temple_bgra(bgra, width, height, &ocr_lines)
        .ok_or_else(|| "No se pudo analizar el tablero del Templo".to_string())
}
