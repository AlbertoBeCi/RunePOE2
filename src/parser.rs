use crate::ocr::OcrLine;
use crate::prices::PriceDb;
use strsim::jaro_winkler;

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct DetectedRow {
    pub raw_text: String,
    pub quantity: u32,
    pub item_name: String,
    pub unit_exalted: f64,
    pub unit_divine: f64,
    pub total_exalted: f64,
    pub total_chaos: f64,
    pub total_divine: f64,
    pub x: i32,
    pub y: i32,
    pub right_x: i32,
    pub height: i32,
    pub is_best: bool,
    pub has_price: bool,
    pub has_qty_prefix: bool,
}

#[derive(Debug, Clone)]
pub struct DetectedPanel {
    pub anchor_right_x: i32,
    pub top_y: i32,
    pub rows: Vec<DetectedRow>,
}

/// Parses a leading quantity like `3x Orb of Alchemy`, `2× Exalted Orb`,
/// or common Windows OCR `1x` misreads (`Ix ...`, `lx ...`, `|x ...`).
#[allow(dead_code)]
pub fn parse_quantity_and_name(raw: &str) -> (u32, String) {
    let (qty, name, _) = parse_quantity_and_name_flagged(raw);
    (qty, name)
}

fn try_parse_qty_prefix(prefix: &str) -> Option<u32> {
    if prefix.is_empty() || prefix.len() > 4 {
        return None;
    }
    let normalized: String = prefix
        .chars()
        .map(|c| match c {
            'I' | 'i' | 'l' | '|' | '!' => '1',
            't' | '[' | ']' | '\'' | '’' | '`' | 'j' | 'J' if prefix.len() == 1 => '1',
            'O' | 'o' if prefix.len() > 1 => '0',
            'S' | 's' => '5',
            _ => c,
        })
        .collect();
    if normalized.chars().all(|c| c.is_ascii_digit()) {
        normalized.parse::<u32>().ok().map(|q| q.max(1))
    } else {
        None
    }
}

pub fn parse_quantity_and_name_flagged(raw: &str) -> (u32, String, bool) {
    let trimmed = raw.trim();
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();

    // Scan the first 3 whitespace tokens in case a rune icon produced leading garbage (e.g. "@ 1x Thane...")
    for (ti, tok) in tokens.iter().take(3).enumerate() {
        if let Some((idx, sep_len)) = tok
            .char_indices()
            .find(|&(i, c)| i > 0 && i <= 4 && matches!(c, 'x' | 'X' | '×'))
            .map(|(i, c)| (i, c.len_utf8()))
        {
            if let Some(qty) = try_parse_qty_prefix(&tok[..idx]) {
                let tail_in_tok = tok[idx + sep_len..].trim();
                let rest = if ti + 1 < tokens.len() {
                    tokens[ti + 1..].join(" ")
                } else {
                    String::new()
                };
                let name = match (tail_in_tok.is_empty(), rest.is_empty()) {
                    (false, false) => format!("{tail_in_tok} {rest}"),
                    (false, true) => tail_in_tok.to_string(),
                    (true, false) => rest,
                    (true, true) => continue,
                };
                return (qty, name, true);
            }
        }
    }

    (1, trimmed.to_string(), false)
}

/// Fallback when OCR drops the `x` after a leading quantity (e.g. `"3 Orb of Alchemy"`).
fn parse_bare_digit_quantity(raw: &str) -> Option<(u32, String)> {
    let trimmed = raw.trim();
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let first = parts.next()?.trim();
    let rest = parts.next()?.trim();
    if rest.len() < 4 || first.is_empty() || first.len() > 2 || !first.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let qty = first.parse::<u32>().ok()?;
    if (1..=20).contains(&qty) {
        Some((qty, rest.to_string()))
    } else {
        None
    }
}

fn is_runeshape_header(text: &str) -> bool {
    let lower = text.to_lowercase();
    if lower.contains("runeshape") || lower.contains("combinations") {
        return true;
    }
    jaro_winkler(&lower, "runeshape combinations") >= 0.78
}

pub fn detect_panel(lines: &[OcrLine], db: &PriceDb) -> Option<DetectedPanel> {
    let header_y: Option<i32> = lines
        .iter()
        .filter(|l| is_runeshape_header(&l.text))
        .map(|l| l.y)
        .min();

    let mut candidates: Vec<DetectedRow> = Vec::new();
    for line in lines {
        let (mut qty, item_query, mut has_qty_prefix) =
            parse_quantity_and_name_flagged(&line.text);

        // If no Nx prefix was found, check for a bare leading quantity (e.g. "3 Orb of Alchemy")
        // BEFORE fuzzy-matching, so Levenshtein doesn't swallow the digit into the item name.
        if !has_qty_prefix {
            if let Some((bare_qty, bare_name)) = parse_bare_digit_quantity(&line.text) {
                let bare_price = db.find_item(&bare_name);
                let bare_unpriced = if bare_price.is_none() {
                    crate::runeshape_items::find_runeshape_item(&bare_name)
                } else {
                    None
                };
                if bare_price.is_some() || bare_unpriced.is_some() {
                    qty = bare_qty;
                    has_qty_prefix = true;
                    if let Some(price_item) = bare_price {
                        let q = qty as f64;
                        candidates.push(DetectedRow {
                            raw_text: line.text.clone(),
                            quantity: qty,
                            item_name: price_item.name.clone(),
                            unit_exalted: price_item.exalted_value,
                            unit_divine: price_item.divine_value,
                            total_exalted: price_item.exalted_value * q,
                            total_chaos: price_item.chaos_value * q,
                            total_divine: price_item.divine_value * q,
                            x: line.x,
                            y: line.y,
                            right_x: line.right_x(),
                            height: line.height,
                            is_best: false,
                            has_price: true,
                            has_qty_prefix,
                        });
                    } else if let Some(unpriced_name) = bare_unpriced {
                        candidates.push(DetectedRow {
                            raw_text: line.text.clone(),
                            quantity: qty,
                            item_name: unpriced_name.to_string(),
                            unit_exalted: 0.0,
                            unit_divine: 0.0,
                            total_exalted: 0.0,
                            total_chaos: 0.0,
                            total_divine: 0.0,
                            x: line.x,
                            y: line.y,
                            right_x: line.right_x(),
                            height: line.height,
                            is_best: false,
                            has_price: false,
                            has_qty_prefix,
                        });
                    }
                    continue;
                }
            }
        }

        let matched_price = db.find_item(&item_query);
        let matched_unpriced = if matched_price.is_none() {
            crate::runeshape_items::find_runeshape_item(&item_query)
        } else {
            None
        };

        if let Some(price_item) = matched_price {
            let q = qty as f64;
            candidates.push(DetectedRow {
                raw_text: line.text.clone(),
                quantity: qty,
                item_name: price_item.name.clone(),
                unit_exalted: price_item.exalted_value,
                unit_divine: price_item.divine_value,
                total_exalted: price_item.exalted_value * q,
                total_chaos: price_item.chaos_value * q,
                total_divine: price_item.divine_value * q,
                x: line.x,
                y: line.y,
                right_x: line.right_x(),
                height: line.height,
                is_best: false,
                has_price: true,
                has_qty_prefix,
            });
        } else if let Some(unpriced_name) = matched_unpriced {
            candidates.push(DetectedRow {
                raw_text: line.text.clone(),
                quantity: qty,
                item_name: unpriced_name.to_string(),
                unit_exalted: 0.0,
                unit_divine: 0.0,
                total_exalted: 0.0,
                total_chaos: 0.0,
                total_divine: 0.0,
                x: line.x,
                y: line.y,
                right_x: line.right_x(),
                height: line.height,
                is_best: false,
                has_price: false,
                has_qty_prefix,
            });
        }
    }

    if candidates.is_empty() {
        return None;
    }

    candidates.sort_by_key(|r| r.y);

    // Group vertically aligned rows with a consistent right edge (right-aligned reward labels)
    let mut clusters: Vec<Vec<DetectedRow>> = Vec::new();
    for row in candidates {
        let mut placed = false;
        for cluster in &mut clusters {
            let first = &cluster[0];
            let last = cluster.last().unwrap();
            let dy_last = row.y - last.y;
            let span = row.y - first.y;
            let dr = (row.right_x - first.right_x).abs();
            if dy_last >= 14 && span <= 950 && dr <= 95 {
                cluster.push(row.clone());
                placed = true;
                break;
            }
        }
        if !placed {
            clusters.push(vec![row]);
        }
    }

    // Pick the largest valid cluster
    let best_cluster = clusters
        .into_iter()
        .filter(|c| {
            if c.len() >= 2 || (c.len() == 1 && c[0].has_qty_prefix) {
                return true;
            }
            if let Some(hy) = header_y {
                return c[0].y > hy && (c[0].y - hy) < 400;
            }
            false
        })
        .max_by_key(|c| c.len())?;

    let mut rows = best_cluster;
    let anchor_right_x = rows.iter().map(|r| r.right_x).max().unwrap_or(0);
    let top_y = header_y
        .filter(|&hy| hy < rows[0].y && (rows[0].y - hy) < 120)
        .unwrap_or(rows[0].y);

    if let Some((best_idx, _)) = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.has_price && r.total_exalted > 0.0)
        .max_by(|(_, a), (_, b)| a.total_exalted.total_cmp(&b.total_exalted))
    {
        rows[best_idx].is_best = true;
    }

    Some(DetectedPanel {
        anchor_right_x,
        top_y,
        rows,
    })
}

/// Merges Pass 1 (full screen) and Pass 2 (2x cropped) panels so no row detected
/// in either pass is lost. Prefers Pass 2 rows when both detect the same Y row.
pub fn merge_panels(p1: Option<DetectedPanel>, p2: Option<DetectedPanel>) -> Option<DetectedPanel> {
    match (p1, p2) {
        (None, None) => None,
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (Some(a), Some(b)) => {
            let mut merged: Vec<DetectedRow> = b.rows;
            for r in &mut merged {
                r.is_best = false;
            }
            for r1 in a.rows {
                let exists = merged.iter().any(|r2| (r2.y - r1.y).abs() <= 16);
                if !exists {
                    let mut r = r1;
                    r.is_best = false;
                    merged.push(r);
                }
            }
            merged.sort_by_key(|r| r.y);
            let anchor_right_x = merged
                .iter()
                .map(|r| r.right_x)
                .max()
                .unwrap_or(b.anchor_right_x.max(a.anchor_right_x));
            let top_y = a.top_y.min(b.top_y);
            if let Some((best_idx, _)) = merged
                .iter()
                .enumerate()
                .filter(|(_, r)| r.has_price && r.total_exalted > 0.0)
                .max_by(|(_, x), (_, y)| x.total_exalted.total_cmp(&y.total_exalted))
            {
                merged[best_idx].is_best = true;
            }
            Some(DetectedPanel {
                anchor_right_x,
                top_y,
                rows: merged,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prices::{CurrencyRates, PriceCache, PriceItem};

    fn sample_db() -> PriceDb {
        let cache = PriceCache {
            league: "Conquerors of Wraeclast".to_string(),
            updated_at_unix: 1_700_000_000,
            updated_at_iso: "2026-01-01T00:00:00Z".to_string(),
            rates: CurrencyRates {
                exalted_per_divine: 150.0,
                chaos_per_divine: 25.0,
            },
            items: vec![
                PriceItem {
                    id: "alch".into(),
                    name: "Orb of Alchemy".into(),
                    category: "Currency".into(),
                    divine_value: 0.01,
                    chaos_value: 0.25,
                    exalted_value: 1.5,
                    volume_primary_value: 100.0,
                },
                PriceItem {
                    id: "bauble".into(),
                    name: "Glassblower's Bauble".into(),
                    category: "Currency".into(),
                    divine_value: 0.02,
                    chaos_value: 0.5,
                    exalted_value: 3.0,
                    volume_primary_value: 100.0,
                },
                PriceItem {
                    id: "regal".into(),
                    name: "Regal Orb".into(),
                    category: "Currency".into(),
                    divine_value: 0.005,
                    chaos_value: 0.125,
                    exalted_value: 0.75,
                    volume_primary_value: 100.0,
                },
                PriceItem {
                    id: "exalted".into(),
                    name: "Exalted Orb".into(),
                    category: "Currency".into(),
                    divine_value: 0.0066,
                    chaos_value: 0.166,
                    exalted_value: 1.0,
                    volume_primary_value: 1000.0,
                },
            ],
        };
        PriceDb::from_cache(cache)
    }

    #[test]
    fn test_parse_quantity_and_name() {
        assert_eq!(
            parse_quantity_and_name("3x Orb of Alchemy"),
            (3, "Orb of Alchemy".to_string())
        );
        assert_eq!(
            parse_quantity_and_name("2X Glassblower's Bauble"),
            (2, "Glassblower's Bauble".to_string())
        );
        assert_eq!(
            parse_quantity_and_name("Divine Orb"),
            (1, "Divine Orb".to_string())
        );
        assert_eq!(
            parse_quantity_and_name("Ix Chaos Orb"),
            (1, "Chaos Orb".to_string())
        );
        assert_eq!(
            parse_quantity_and_name("lx Orb of Alchemy"),
            (1, "Orb of Alchemy".to_string())
        );
        assert_eq!(
            parse_quantity_and_name("|x Regal Orb"),
            (1, "Regal Orb".to_string())
        );
        assert_eq!(
            parse_quantity_and_name("@ 1x Thane Girt's Rune of Wildness"),
            (1, "Thane Girt's Rune of Wildness".to_string())
        );
        assert_eq!(
            parse_quantity_and_name("IX T hane Girt's Rune of Wildness"),
            (1, "T hane Girt's Rune of Wildness".to_string())
        );
    }

    #[test]
    fn test_detect_panel_with_skipped_rows_in_middle() {
        let db = sample_db();
        let lines = vec![
            OcrLine {
                text: "Runeshape Combinations".into(),
                x: 200,
                y: 85,
                width: 180,
                height: 20,
            },
            OcrLine {
                text: "Ix Orb of Alchemy".into(),
                x: 360,
                y: 120,
                width: 150,
                height: 18,
            },
            // Simulate 3 skipped rows (~150px gap) before the next matched row
            OcrLine {
                text: "3x Glassblower's Bauble".into(),
                x: 320,
                y: 290,
                width: 190,
                height: 18,
            },
        ];

        let panel = detect_panel(&lines, &db).expect("panel should stay intact across skipped rows");
        assert_eq!(panel.rows.len(), 2);
        assert_eq!(panel.rows[0].quantity, 1);
        assert_eq!(panel.rows[0].item_name, "Orb of Alchemy");
        assert!(panel.rows[1].is_best);
    }

    #[test]
    fn test_detect_single_priced_row_with_unpriced_saga() {
        let db = sample_db();
        let lines = vec![
            OcrLine {
                text: "1x Clhtred's Saga".into(),
                x: 231,
                y: 92,
                width: 79,
                height: 12,
            },
            OcrLine {
                text: "3x Orb of Alchemy".into(),
                x: 231,
                y: 140,
                width: 79,
                height: 12,
            },
        ];

        let panel = detect_panel(&lines, &db).expect("panel with unpriced + 1 priced row should detect");
        assert_eq!(panel.rows.len(), 2);
        assert_eq!(panel.rows[0].item_name, "Uhtred's Saga");
        assert!(!panel.rows[0].has_price);
        assert!(!panel.rows[0].is_best);
        assert_eq!(panel.rows[1].item_name, "Orb of Alchemy");
        assert!(panel.rows[1].has_price);
        assert!(panel.rows[1].is_best);

        // Also test a single priced row with Nx prefix and no header
        let single = vec![OcrLine {
            text: "3x Orb of Alchemy".into(),
            x: 231,
            y: 140,
            width: 79,
            height: 12,
        }];
        let single_panel = detect_panel(&single, &db).expect("single Nx row should detect");
        assert_eq!(single_panel.rows.len(), 1);
        assert!(single_panel.rows[0].is_best);
    }

    #[test]
    fn test_detect_panel_and_best_row() {
        let db = sample_db();
        let lines = vec![
            OcrLine {
                text: "Runeshape Combinations".into(),
                x: 200,
                y: 85,
                width: 180,
                height: 20,
            },
            OcrLine {
                text: "3x Orb of Alchemy".into(),
                x: 360,
                y: 120,
                width: 150,
                height: 18,
            },
            OcrLine {
                text: "3x Glassblower's Bauble".into(),
                x: 320,
                y: 162,
                width: 190,
                height: 18,
            },
            OcrLine {
                text: "2x Glassblowers Bauble".into(), // slight OCR missing apostrophe
                x: 325,
                y: 204,
                width: 185,
                height: 18,
            },
            OcrLine {
                text: "3x Regal Orb".into(),
                x: 400,
                y: 246,
                width: 110,
                height: 18,
            },
            OcrLine {
                text: "2x Exalted Orb".into(),
                x: 390,
                y: 288,
                width: 120,
                height: 18,
            },
        ];

        let panel = detect_panel(&lines, &db).expect("panel should be detected");
        assert_eq!(panel.rows.len(), 5);
        assert_eq!(panel.rows[1].item_name, "Glassblower's Bauble");
        assert!(panel.rows[1].is_best);
        assert!(!panel.rows[0].is_best);
        assert_eq!(panel.rows[2].quantity, 2);
    }

    #[test]
    fn test_bare_digit_and_tx_and_merge_panels() {
        let db = sample_db();
        assert_eq!(
            parse_quantity_and_name("tx Orb of Alchemy"),
            (1, "Orb of Alchemy".to_string())
        );
        assert_eq!(
            parse_quantity_and_name("'x Thane Grannell's Rune of Mastery"),
            (1, "Thane Grannell's Rune of Mastery".to_string())
        );

        let p1_lines = vec![
            OcrLine {
                text: "3 Orb of Alchemy".into(), // dropped 'x'
                x: 360,
                y: 120,
                width: 150,
                height: 18,
            },
        ];
        let p2_lines = vec![
            OcrLine {
                text: "2x Glassblower's Bauble".into(),
                x: 325,
                y: 165,
                width: 185,
                height: 18,
            },
        ];

        let p1 = detect_panel(&p1_lines, &db);
        let p2 = detect_panel(&p2_lines, &db);
        let merged = merge_panels(p1, p2).expect("merged panel should have both rows");
        assert_eq!(merged.rows.len(), 2);
        assert_eq!(merged.rows[0].quantity, 3);
        assert_eq!(merged.rows[0].item_name, "Orb of Alchemy");
        assert_eq!(merged.rows[1].item_name, "Glassblower's Bauble");
        assert!(merged.rows[1].is_best);
    }
}
