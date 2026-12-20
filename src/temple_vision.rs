use crate::ocr::{self, OcrLine};
use crate::temple_solver::{
    solve_fastest_to_atziri, RoomCard, TemplePlan, TempleTile, TileKind, DIR_ALL, DIR_NE, DIR_NW,
    DIR_SE, DIR_SW,
};
use std::path::Path;
use strsim::jaro_winkler;
use windows::core::HSTRING;
use windows::Graphics::Imaging::{
    BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform,
};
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

fn is_wall(r: u8, g: u8, b: u8) -> bool {
    r > 44 && g > 35 && r.saturating_sub(b) > 13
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

/// Returns (avg_lum, red_ratio, silver_ratio) inside a tight centered box where Path tiles are dark
/// and placed Content Rooms display their room icon.
fn tile_center_stats(bgra: &[u8], w: u32, h: u32, cx: i32, cy: i32, rad: i32) -> (f32, f32, f32) {
    let mut lum_sum = 0f32;
    let mut red = 0u32;
    let mut sil = 0u32;
    let mut total = 0u32;
    let mut dy = -rad;
    while dy <= rad {
        let mut dx = -rad;
        while dx <= rad {
            let (r, g, b) = px_rgb(bgra, w, h, cx + dx, cy + dy);
            lum_sum += (r as f32 + g as f32 + b as f32) / 3.0;
            if r > 70 && r.saturating_sub(g) > 30 && r.saturating_sub(b) > 35 {
                red += 1;
            }
            if is_silver(r, g, b) {
                sil += 1;
            }
            total += 1;
            dx += 2;
        }
        dy += 2;
    }
    if total == 0 {
        (0.0, 0.0, 0.0)
    } else {
        let tf = total as f32;
        (lum_sum / tf, red as f32 / tf, sil as f32 / tf)
    }
}

/// Detects PoE 2's live green placement highlights on an empty tile:
/// 0 = not highlighted / forbidden, 1 = dim green valid, 2 = bright green synergy/upgrade.
fn tile_green_level(bgra: &[u8], w: u32, h: u32, cxf: f32, cyf: f32, sx: f32, sy: f32) -> u8 {
    let mut bright_edges = 0u32;
    let mut dim_edges = 0u32;
    for &(du, dv) in &[(0.35f32, 0.0f32), (-0.35, 0.0), (0.0, 0.35), (0.0, -0.35)] {
        let ex = (cxf + (du - dv) * sx).round() as i32;
        let ey = (cyf - (du + dv) * sy).round() as i32;
        let mut max_g: i32 = 0;
        for dy in -4..=4 {
            for dx in -4..=4 {
                let (r, g, b) = px_rgb(bgra, w, h, ex + dx, ey + dy);
                let excess = g as i32 - r.max(b) as i32;
                if excess > max_g {
                    max_g = excess;
                }
            }
        }
        if max_g >= 16 {
            bright_edges += 1;
        }
        if max_g >= 6 {
            dim_edges += 1;
        }
    }
    if bright_edges >= 2 {
        2
    } else if dim_edges >= 2 {
        1
    } else {
        0
    }
}

/// Checks whether a corridor with BOTH left and right parallel gold walls exits along (du, dv).
fn has_corridor_exit(
    bgra: &[u8],
    w: u32,
    h: u32,
    cx: f32,
    cy: f32,
    du: i32,
    dv: i32,
    sx: f32,
    sy: f32,
    min_hits: u32,
) -> bool {
    let rx = ((du - dv) as f32) * sx;
    let ry = ((-du - dv) as f32) * sy;
    let (qx, qy) = if du != 0 { (-sx, -sy) } else { (sx, -sy) };

    let mut left_hits = 0u32;
    let mut right_hits = 0u32;
    for &t in &[0.22f32, 0.30, 0.38, 0.46] {
        let bx = cx + rx * t;
        let by = cy + ry * t;
        let mut l_ok = false;
        let mut r_ok = false;
        for k in 4..18 {
            let off = (k as f32) * 0.02;
            let (lr, lg, lb) = px_rgb(
                bgra,
                w,
                h,
                (bx - qx * off).round() as i32,
                (by - qy * off).round() as i32,
            );
            if is_wall(lr, lg, lb) {
                l_ok = true;
            }
            let (rr, rg, rb) = px_rgb(
                bgra,
                w,
                h,
                (bx + qx * off).round() as i32,
                (by + qy * off).round() as i32,
            );
            if is_wall(rr, rg, rb) {
                r_ok = true;
            }
        }
        if l_ok {
            left_hits += 1;
        }
        if r_ok {
            right_hits += 1;
        }
    }
    left_hits >= min_hits && right_hits >= min_hits
}

/// Returns (x0, y0, width, height) of the left Room Cards diamond strip,
/// kept clear of the overlay badge placed to the right of each card.
pub fn card_diamond_strip_rect(screen_w: u32, screen_h: u32) -> (i32, i32, i32, i32) {
    let hf = screen_h as f32;
    let x0 = (0.220 * hf).round().max(0.0) as i32;
    let x1 = (0.305 * hf).round().min(screen_w as f32 - 1.0) as i32;
    let y0 = (0.160 * hf).round().max(0.0) as i32;
    let y1 = (0.850 * hf).round().min(screen_h as f32 - 1.0) as i32;
    (x0, y0, (x1 - x0 + 1).max(1), (y1 - y0 + 1).max(1))
}

/// Fast pixel-only detector returning the vertical centers (relative to full screen height)
/// of all visible Room Card diamonds inside a captured strip region.
pub fn detect_card_ys_in_strip(bgra: &[u8], strip_w: u32, strip_h: u32, full_h: u32, strip_y0: i32) -> Vec<i32> {
    let hf = full_h as f32;
    let min_band_h = (0.055 * hf).round().max(12.0) as i32;
    let mut bands: Vec<(i32, i32)> = Vec::new();
    let mut in_band = false;
    let mut start = 0i32;
    let mut gap = 0i32;

    for y in 0..strip_h as i32 {
        let mut c = 0u32;
        let mut x = 0i32;
        while x < strip_w as i32 {
            let (r, g, b) = px_rgb(bgra, strip_w, strip_h, x, y);
            if r > 65 && g > 50 && r.saturating_sub(b) > 20 {
                c += 1;
            }
            x += 2;
        }
        if c >= 2 {
            if !in_band {
                in_band = true;
                start = y;
            }
            gap = 0;
        } else if in_band {
            gap += 1;
            if gap > 4 {
                let end = y - gap;
                if end - start >= min_band_h {
                    bands.push((start, end));
                }
                in_band = false;
            }
        }
    }
    if in_band {
        let end = strip_h as i32 - 1 - gap;
        if end - start >= min_band_h {
            bands.push((start, end));
        }
    }

    let slot_h = 0.1015 * hf;
    let mut ys = Vec::new();
    for (by0, by1) in bands {
        let bh = (by1 - by0) as f32;
        if bh > 0.12 * hf {
            let n = (bh / slot_h).round().max(1.0) as usize;
            let step = bh / (n as f32);
            for k in 0..n {
                let cy = by0 as f32 + (k as f32 + 0.5) * step;
                ys.push(strip_y0 + cy.round() as i32);
            }
        } else {
            ys.push(strip_y0 + (by0 + by1) / 2);
        }
    }
    ys
}

pub fn card_ys_changed(prev: &[i32], cur: &[i32]) -> bool {
    if prev.len() != cur.len() {
        return true;
    }
    prev.iter()
        .zip(cur.iter())
        .any(|(a, b)| (a - b).abs() >= 10)
}

fn find_card_diamonds(bgra: &[u8], w: u32, h: u32) -> Vec<(f32, f32, f32, f32)> {
    let hf = h as f32;
    let (x0, y0, sw, sh) = card_diamond_strip_rect(w, h);
    let x1 = x0 + sw - 1;
    let y1 = y0 + sh - 1;
    let min_band_h = (0.055 * hf).round().max(12.0) as i32;

    let mut bands: Vec<(i32, i32)> = Vec::new();
    let mut in_band = false;
    let mut start = 0i32;
    let mut gap = 0i32;

    for y in y0..=y1 {
        let mut c = 0u32;
        let mut x = x0;
        while x <= x1 {
            let (r, g, b) = px_rgb(bgra, w, h, x, y);
            if r > 65 && g > 50 && r.saturating_sub(b) > 20 {
                c += 1;
            }
            x += 2;
        }
        if c >= 2 {
            if !in_band {
                in_band = true;
                start = y;
            }
            gap = 0;
        } else if in_band {
            gap += 1;
            if gap > 4 {
                let end = y - gap;
                if end - start >= min_band_h {
                    bands.push((start, end));
                }
                in_band = false;
            }
        }
    }
    if in_band {
        let end = y1 - gap;
        if end - start >= min_band_h {
            bands.push((start, end));
        }
    }

    let mut sub_bands: Vec<(i32, i32)> = Vec::new();
    let slot_h = 0.1015 * hf;
    for (by0, by1) in bands {
        let bh = (by1 - by0) as f32;
        if bh > 0.12 * hf {
            let n = (bh / slot_h).round().max(1.0) as usize;
            let step = bh / (n as f32);
            for k in 0..n {
                sub_bands.push((
                    by0 + ((k as f32) * step).round() as i32,
                    by0 + (((k + 1) as f32) * step).round() as i32,
                ));
            }
        } else {
            sub_bands.push((by0, by1));
        }
    }

    let mut cards = Vec::new();
    for (by0, by1) in sub_bands {
        let mut min_x = i32::MAX;
        let mut max_x = i32::MIN;
        let mut min_y = i32::MAX;
        let mut max_y = i32::MIN;
        let mut count = 0u32;

        for y in by0..=by1 {
            for x in x0..=x1 {
                let (r, g, b) = px_rgb(bgra, w, h, x, y);
                if r > 65 && g > 50 && r.saturating_sub(b) > 20 {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                    count += 1;
                }
            }
        }

        if count >= 25 && (max_x - min_x) >= 20 && (max_y - min_y) >= 20 {
            let cx = (min_x + max_x) as f32 * 0.5;
            let cy = (min_y + max_y) as f32 * 0.5;
            let csx = (max_x - min_x) as f32 * 0.5;
            let csy = (max_y - min_y) as f32 * 0.5;
            cards.push((cx, cy, csx, csy));
        }
    }
    cards
}

fn card_center_bright_ratio(bgra: &[u8], w: u32, h: u32, cx: i32, cy: i32, rad: i32) -> f32 {
    let mut bright = 0u32;
    let mut total = 0u32;
    for y in (cy - rad)..=(cy + rad) {
        for x in (cx - rad)..=(cx + rad) {
            let (r, g, b) = px_rgb(bgra, w, h, x, y);
            total += 1;
            if r.max(g).max(b) > 75 {
                bright += 1;
            }
        }
    }
    if total == 0 {
        1.0
    } else {
        bright as f32 / total as f32
    }
}

fn detect_doors_two_wall(
    bgra: &[u8],
    w: u32,
    h: u32,
    cx: f32,
    cy: f32,
    sx: f32,
    sy: f32,
    min_hits: u32,
) -> u8 {
    let mut doors = 0u8;
    if has_corridor_exit(bgra, w, h, cx, cy, 1, 0, sx, sy, min_hits) {
        doors |= DIR_NE;
    }
    if has_corridor_exit(bgra, w, h, cx, cy, -1, 0, sx, sy, min_hits) {
        doors |= DIR_SW;
    }
    if has_corridor_exit(bgra, w, h, cx, cy, 0, 1, sx, sy, min_hits) {
        doors |= DIR_NW;
    }
    if has_corridor_exit(bgra, w, h, cx, cy, 0, -1, sx, sy, min_hits) {
        doors |= DIR_SE;
    }
    doors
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
    let sx = 0.0486 * hf;
    let sy = 0.0414 * hf;
    let (atziri_x, atziri_y) = refine_atziri_center(bgra, width, height);

    let mut grid = [[TempleTile::default(); 9]; 9];
    for u in 0..9usize {
        for v in 0..9usize {
            let cxf = atziri_x as f32 + ((u as f32) - 9.0) * sx - ((v as f32) - 4.0) * sx;
            let cyf = atziri_y as f32 - ((u as f32) - 9.0) * sy - ((v as f32) - 4.0) * sy;
            let cx = cxf.round() as i32;
            let cy = cyf.round() as i32;

            let rad = (0.014 * hf).round().max(10.0) as i32;
            let icon_rad = (0.009 * hf).round().max(6.0) as i32;
            let gold = count_gold_box(bgra, width, height, cx, cy, rad, 2);
            let sil = count_silver_box(bgra, width, height, cx, cy, rad - 2, 2);
            let (avg_lum, red_ratio, _sil_ratio) =
                tile_center_stats(bgra, width, height, cx, cy, icon_rad);
            let doors = detect_doors_two_wall(bgra, width, height, cxf, cyf, sx, sy, 2);

            let kind = if u == 0 && v == 4 {
                TileKind::Path
            } else if sil >= 14 && gold < 15 && u >= 2 {
                TileKind::Architect
            } else if red_ratio >= 0.20 {
                TileKind::Guardhouse
            } else if avg_lum >= 38.0 && red_ratio >= 0.05 {
                TileKind::Commander
            } else if avg_lum >= 38.0 {
                TileKind::ContentRoom
            } else if doors != 0 || gold >= 16 {
                TileKind::Path
            } else {
                TileKind::Empty
            };

            let final_doors = if u == 0 && v == 4 {
                DIR_NE | DIR_NW | DIR_SE
            } else {
                doors
            };
            let valid_green = if kind == TileKind::Empty {
                tile_green_level(bgra, width, height, cxf, cyf, sx, sy)
            } else {
                0
            };

            grid[u][v] = TempleTile {
                kind,
                doors: final_doors,
                valid_green,
                screen_x: cx,
                screen_y: cy,
            };
        }
    }

    // Detect Room Cards dynamically (works for 1..6 cards regardless of vertical centering)
    let card_diamonds = find_card_diamonds(bgra, width, height);
    let mut cards = Vec::new();
    for (slot, (card_cx, card_cy, csx, csy)) in card_diamonds.into_iter().enumerate() {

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
            let d = (l.y + l.height / 2 - card_cy.round() as i32).abs();
            if d < max_dy && d < best_dist {
                best_dist = d;
                best_name = l.text.trim().to_string();
            }
        }
        if best_name.is_empty() {
            best_name = format!("Room {}", slot + 1);
        }

        let visual_doors =
            detect_doors_two_wall(bgra, width, height, card_cx, card_cy, csx, csy, 2);
        let center_rad = (0.012 * hf).round().max(6.0) as i32;
        let bright_ratio = card_center_bright_ratio(
            bgra,
            width,
            height,
            card_cx.round() as i32,
            card_cy.round() as i32,
            center_rad,
        );
        let lower_name = best_name.to_lowercase();
        let name_is_path = lower_name.contains("path");
        let visual_is_path = bright_ratio < 0.20 && visual_doors.count_ones() >= 2;
        let is_path = name_is_path || visual_is_path;
        if is_path {
            best_name = "Path".to_string();
        }
        let doors = if is_path { visual_doors } else { DIR_ALL };

        cards.push(RoomCard {
            slot,
            name: best_name,
            is_path,
            doors,
            screen_x: card_cx.round() as i32,
            screen_y: card_cy.round() as i32,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_real_temple_screenshots_21_9_and_16_9() {
        let samples = [
            (
                "21:9",
                r"C:\Users\Muro\.gemini\antigravity\brain\ffc7b781-33c1-422e-bfc5-e33a69c7c916\.user_uploaded\media_1797805607224_e9a25ee9.jpg",
            ),
            (
                "21:9-live",
                r"C:\Users\Muro\.gemini\antigravity\brain\ffc7b781-33c1-422e-bfc5-e33a69c7c916\.user_uploaded\media_1797806282340_d2386e9e.jpg",
            ),
            (
                "5-cards-21:9",
                r"C:\Users\Muro\.gemini\antigravity\brain\ffc7b781-33c1-422e-bfc5-e33a69c7c916\.user_uploaded\media_1797806733284_abcb407f.jpg",
            ),
            (
                "1-card-guardhouse",
                r"C:\Users\Muro\.gemini\antigravity\brain\ffc7b781-33c1-422e-bfc5-e33a69c7c916\.user_uploaded\media_1797807706346_d9440154.jpg",
            ),
            (
                "16:9",
                r"C:\Users\Muro\.gemini\antigravity\brain\ffc7b781-33c1-422e-bfc5-e33a69c7c916\.user_uploaded\media_1797792416502_21009025.jpg",
            ),
        ];

        for (label, raw_path) in samples {
            let p = Path::new(raw_path);
            if !p.exists() {
                continue;
            }
            let plan = analyze_temple_file(p)
                .unwrap_or_else(|e| panic!("{label} analyze_temple_file failed: {e}"));

            if label == "1-card-guardhouse" {
                assert_eq!(plan.steps.len(), 1, "{label}: expected 1 Guardhouse step");
                assert!(plan.steps[0].is_side_room, "{label}: Guardhouse must be a side room");
                let pos = (plan.steps[0].target_u, plan.steps[0].target_v);
                assert!(
                    pos == (3, 8) || pos == (4, 7),
                    "{label}: expected bright-green synergy tile (3,8) or (4,7) next to Commander, got {pos:?} (card='{}')",
                    plan.steps[0].card_name
                );
                continue;
            }

            if label == "5-cards-21:9" {
                // Content rooms must never be placed on the main highway (is_side_room == false)
                assert!(
                    plan.steps.iter().filter(|s| !s.is_side_room).all(|s| s.card_slot == 0),
                    "{label}: only Path cards may have is_side_room == false"
                );
                assert!(
                    plan.steps.iter().all(|s| !(s.card_slot == 0 && s.target_u == 4 && s.target_v == 4)),
                    "{label}: Card #1 (SO+SE) must not be placed on (4,4) with (5,4) baked!"
                );
                assert!(
                    plan.route_points.len() >= 2,
                    "{label}: expected >= 2 route_points, got {}",
                    plan.route_points.len()
                );
                continue;
            }

            let path_steps: Vec<_> = plan.steps.iter().filter(|s| !s.is_side_room).collect();
            assert_eq!(
                path_steps.len(),
                1,
                "{label}: expected 1 Path highway step, got {}",
                path_steps.len()
            );
            assert_eq!(
                path_steps[0].card_slot, 3,
                "{label}: expected straight Path Card #4 (slot 3)"
            );
            assert_eq!(
                (path_steps[0].target_u, path_steps[0].target_v),
                (3, 4),
                "{label}: expected target (3,4), got ({},{})",
                path_steps[0].target_u,
                path_steps[0].target_v
            );
            assert!(
                plan.steps.iter().filter(|s| s.is_side_room).all(|s| s.target_v != 4 || s.target_u < 4),
                "{label}: side rooms must never block (4,4)..(8,4)"
            );
            let expected_rem = if label == "21:9-live" { 7 } else { 5 };
            assert_eq!(
                plan.remaining_steps_to_atziri, expected_rem,
                "{label}: expected {expected_rem} remaining steps, got {}",
                plan.remaining_steps_to_atziri
            );
            assert!(
                plan.route_points.len() >= 2,
                "{label}: expected >= 2 route_points, got {}",
                plan.route_points.len()
            );
        }
    }

    #[test]
    fn test_card_ys_changed() {
        assert!(!card_ys_changed(&[192, 276, 361], &[195, 279, 360]));
        assert!(card_ys_changed(&[192, 276, 361], &[238, 320]));
        assert!(card_ys_changed(&[192, 276], &[238, 320]));
    }
}
