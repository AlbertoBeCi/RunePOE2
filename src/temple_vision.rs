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

fn count_red_banner(bgra: &[u8], w: u32, h: u32, cx: i32, cy: i32, rad: i32) -> u32 {
    let mut cnt = 0u32;
    let mut dy = -rad;
    while dy <= rad {
        let mut dx = -rad;
        while dx <= rad {
            let (r, g, b) = px_rgb(bgra, w, h, cx + dx, cy + dy);
            if r > 70 && r.saturating_sub(g) > 30 && r.saturating_sub(b) > 35 {
                cnt += 1;
            }
            dx += 2;
        }
        dy += 2;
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

fn refine_card_diamond(
    bgra: &[u8],
    w: u32,
    h: u32,
    approx_x: i32,
    approx_y: i32,
    rad: i32,
) -> Option<(f32, f32, f32, f32)> {
    let mut min_x = i32::MAX;
    let mut max_x = i32::MIN;
    let mut min_y = i32::MAX;
    let mut max_y = i32::MIN;
    let mut count = 0u32;

    let y0 = (approx_y - rad).max(0);
    let y1 = (approx_y + rad).min(h as i32 - 1);
    let x0 = (approx_x - rad).max(0);
    let x1 = (approx_x + rad).min(w as i32 - 1);

    for y in y0..=y1 {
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
        Some((cx, cy, csx, csy))
    } else {
        None
    }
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
            let gold = count_gold_box(bgra, width, height, cx, cy, rad, 2);
            let sil = count_silver_box(bgra, width, height, cx, cy, rad - 2, 2);
            let red = count_red_banner(bgra, width, height, cx, cy, rad);
            let doors = detect_doors_two_wall(bgra, width, height, cxf, cyf, sx, sy, 2);

            let kind = if u == 0 && v == 4 {
                TileKind::Path
            } else if sil >= 12 && gold < 15 && u >= 2 {
                TileKind::Architect
            } else if red >= 12 {
                TileKind::ContentRoom
            } else if doors != 0 || gold >= 16 {
                TileKind::Path
            } else {
                TileKind::Empty
            };

            let final_doors = if u == 0 && v == 4 {
                DIR_NE
            } else {
                doors
            };

            grid[u][v] = TempleTile {
                kind,
                doors: final_doors,
                screen_x: cx,
                screen_y: cy,
            };
        }
    }

    // Detect up to 6 Room Cards on the left side
    let approx_cx = (0.263 * hf).round() as i32;
    let card_rad = (0.044 * hf).round().max(16.0) as i32;
    let mut cards = Vec::new();
    for slot in 0..6usize {
        let approx_cy = ((0.2284 + (slot as f32) * 0.1021) * hf).round() as i32;
        let Some((card_cx, card_cy, csx, csy)) =
            refine_card_diamond(bgra, width, height, approx_cx, approx_cy, card_rad)
        else {
            continue;
        };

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
            assert!(
                plan.steps.len() >= 4,
                "{label}: expected >= 4 steps, got {} (rem={})",
                plan.steps.len(),
                plan.remaining_steps_to_atziri
            );
            assert_eq!(
                plan.steps[0].card_slot, 3,
                "{label}: expected Card #4 (slot 3), got slot {} ({})",
                plan.steps[0].card_slot, plan.steps[0].card_name
            );
            assert_eq!(
                (plan.steps[0].target_u, plan.steps[0].target_v),
                (3, 4),
                "{label}: expected target (3,4), got ({},{})",
                plan.steps[0].target_u,
                plan.steps[0].target_v
            );
            let max_rem = if label == "21:9-live" { 3 } else { 2 };
            assert!(
                plan.remaining_steps_to_atziri <= max_rem,
                "{label}: expected <= {max_rem} remaining steps, got {}",
                plan.remaining_steps_to_atziri
            );
            assert!(
                plan.route_points.len() >= 2,
                "{label}: expected >= 2 route_points, got {}",
                plan.route_points.len()
            );
        }
    }
}
