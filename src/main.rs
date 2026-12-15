mod capture;
mod config;
mod ocr;
mod overlay;
mod parser;
mod prices;
mod runeshape_items;
mod updater;

use crate::config::{cache_path, Config};
use crate::overlay::{notify_overlay_update, OverlayShared, OverlayState};
use crate::prices::{format_price, format_unit_price, PriceDb};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

fn load_or_refresh_db(cfg: &Config, force: bool) -> Result<PriceDb, String> {
    let cpath = cache_path();
    if !force && cpath.exists() {
        if let Ok(db) = PriceDb::load_from_file(&cpath) {
            if !db.is_stale(cfg.refresh_interval_secs) {
                return Ok(db);
            }
            println!(
                "[Precios] Caché expirado ({}), actualizando desde poe.ninja...",
                db.age_label()
            );
        }
    }

    match prices::fetch_and_save(&cfg.league, &cpath) {
        Ok(cache) => Ok(PriceDb::from_cache(cache)),
        Err(err) => {
            if cpath.exists() {
                eprintln!("[Precios] Error al actualizar ({err}), usando caché local.");
                PriceDb::load_from_file(&cpath)
            } else {
                Err(err)
            }
        }
    }
}

fn run_test_image(cfg: &Config, img_path: &PathBuf) -> Result<(), String> {
    let db = load_or_refresh_db(cfg, false)?;
    println!(
        "[DB] Liga: {} | {} ítems | 1 div = {:.1} ex / {:.1} chaos",
        db.cache.league,
        db.cache.items.len(),
        db.cache.rates.exalted_per_divine,
        db.cache.rates.chaos_per_divine
    );

    let lines = ocr::ocr_from_file(img_path)?;
    println!("[OCR] {} líneas detectadas:", lines.len());
    for l in &lines {
        println!(
            "  [{:>4},{:>4} -> {:>4}, +{:>2}] {}",
            l.x,
            l.y,
            l.right_x(),
            l.height,
            l.text
        );
    }

    match parser::detect_panel(&lines, &db) {
        Some(panel) => {
            println!(
                "\n[Panel] anchor_right_x={}, top_y={}, filas={}:",
                panel.anchor_right_x,
                panel.top_y,
                panel.rows.len()
            );
            for r in &panel.rows {
                let total_str = format_price(
                    r.total_divine,
                    r.total_exalted,
                    r.total_chaos,
                    &cfg.primary_currency,
                );
                let unit_str = format_unit_price(r.unit_exalted, r.unit_divine);
                let best_tag = if r.is_best { " [BEST]" } else { "" };
                println!(
                    "  y={:<4} | {}x {} -> {} ({}){}",
                    r.y, r.quantity, r.item_name, total_str, unit_str, best_tag
                );
            }
        }
        None => {
            println!("\n[Panel] No se detectó el panel de Runeshape Combinations.");
        }
    }
    Ok(())
}

fn main() {
    updater::cleanup_old_binary();
    capture::enable_per_monitor_dpi();
    let cfg = Config::load_or_create();

    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--check-update") {
        println!(
            "RunePolle v{} — comprobando actualizaciones en {}...",
            updater::CURRENT_VERSION,
            cfg.update_repo
        );
        match updater::check_and_apply_update(&cfg.update_repo, true) {
            Ok(true) => {}
            Ok(false) => println!("Ya tienes la última versión (v{}).", updater::CURRENT_VERSION),
            Err(e) => {
                eprintln!("Error comprobando actualizaciones: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if args.iter().any(|a| a == "--refresh-only") {
        match load_or_refresh_db(&cfg, true) {
            Ok(db) => {
                println!(
                    "OK: {} ítems guardados en {} (Liga: {}, 1 div = {:.1} ex, {:.1} chaos)",
                    db.cache.items.len(),
                    cache_path().display(),
                    db.cache.league,
                    db.cache.rates.exalted_per_divine,
                    db.cache.rates.chaos_per_divine
                );
            }
            Err(e) => {
                eprintln!("Error: {e}");
                std::process::exit(1);
            }
        }
        return;
    }

    if let Some(pos) = args.iter().position(|a| a == "--test-image") {
        let Some(path_str) = args.get(pos + 1) else {
            eprintln!("Uso: runepolle --test-image <ruta_imagen>");
            std::process::exit(1);
        };
        if let Err(e) = run_test_image(&cfg, &PathBuf::from(path_str)) {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
        return;
    }

    println!("=== RunePolle v{} ===", updater::CURRENT_VERSION);
    match updater::check_and_apply_update(&cfg.update_repo, cfg.auto_update) {
        Ok(true) => return,
        Ok(false) => {}
        Err(e) => eprintln!("[Update] Aviso: {e}"),
    }
    println!("Cargando base de precios (poe.ninja)...");
    let db = match load_or_refresh_db(&cfg, false) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("No se pudo inicializar la base de precios: {e}");
            std::process::exit(1);
        }
    };
    println!(
        "Versión: v{} | Última actualización: {}",
        updater::CURRENT_VERSION,
        db.updated_at_local_str(true)
    );
    println!(
        "Liga: {} | {} ítems | 1 div = {:.1} ex",
        db.cache.league,
        db.cache.items.len(),
        db.cache.rates.exalted_per_divine
    );
    println!("Atajos globales (modo bajo demanda, 0% CPU en espera):");
    println!("  F7             -> Analizar pantalla y fijar precios hasta clic o Esc");
    println!("  F9             -> Actualizar precios desde poe.ninja ahora");
    println!("  F10            -> Comprobar y descargar actualizaciones ahora");
    println!("  Ctrl+Shift+Q   -> Salir");

    let shared_db = Arc::new(RwLock::new(db));
    let force_scan_flag = Arc::new(AtomicBool::new(false));
    let force_refresh_flag = Arc::new(AtomicBool::new(false));
    let check_update_flag = Arc::new(AtomicBool::new(false));

    let overlay_state = Arc::new(Mutex::new(OverlayState {
        panel: None,
        league: shared_db.read().unwrap().cache.league.clone(),
        cache_age: shared_db.read().unwrap().age_label(),
        last_updated: shared_db.read().unwrap().updated_at_local_str(false),
        pinned: false,
        primary_currency: cfg.primary_currency.clone(),
    }));

    // Background price refresher & F10 update thread
    {
        let db_ref = Arc::clone(&shared_db);
        let state_ref = Arc::clone(&overlay_state);
        let force_ref = Arc::clone(&force_refresh_flag);
        let check_upd = Arc::clone(&check_update_flag);
        let cfg_clone = cfg.clone();

        thread::spawn(move || loop {
            thread::sleep(Duration::from_millis(500));
            if check_upd.swap(false, Ordering::Relaxed) {
                match updater::check_and_apply_update(&cfg_clone.update_repo, true) {
                    Ok(true) => {
                        overlay::request_overlay_quit();
                        break;
                    }
                    Ok(false) => {
                        println!("[Update] Ya tienes la última versión (v{}).", updater::CURRENT_VERSION);
                    }
                    Err(e) => {
                        eprintln!("[Update] Error comprobando actualizaciones: {e}");
                    }
                }
            }
            let forced = force_ref.swap(false, Ordering::Relaxed);
            let stale = db_ref
                .read()
                .map(|d| d.is_stale(cfg_clone.refresh_interval_secs))
                .unwrap_or(true);

            if forced || stale {
                match prices::fetch_and_save(&cfg_clone.league, &cache_path()) {
                    Ok(cache) => {
                        let new_db = PriceDb::from_cache(cache);
                        let league = new_db.cache.league.clone();
                        let count = new_db.cache.items.len();
                        let age = new_db.age_label();
                        let updated_short = new_db.updated_at_local_str(false);
                        let updated_full = new_db.updated_at_local_str(true);
                        if let Ok(mut w) = db_ref.write() {
                            *w = new_db;
                        }
                        if let Ok(mut st) = state_ref.lock() {
                            st.league = league.clone();
                            st.cache_age = age;
                            st.last_updated = updated_short;
                        }
                        println!(
                            "[Precios] Actualizado: {count} ítems ({league}) | Versión: v{} | Última actualización: {updated_full}",
                            updater::CURRENT_VERSION
                        );
                        notify_overlay_update();
                    }
                    Err(e) => {
                        eprintln!("[Precios] Error en actualización automática: {e}");
                    }
                }
            }
        });
    }

    // On-demand screen capture + OCR scanner thread (only scans when F7 is pressed)
    {
        let db_ref = Arc::clone(&shared_db);
        let state_ref = Arc::clone(&overlay_state);
        let force_scan = Arc::clone(&force_scan_flag);
        let debug_ocr = cfg.debug_ocr;

        thread::spawn(move || {
            ocr::init_winrt();
            let mut pinned_until_click = false;
            let mut pinned_at = Instant::now();
            let mut prev_input_down = false;

            loop {
                if pinned_until_click {
                    thread::sleep(Duration::from_millis(30));
                    if !force_scan.load(Ordering::Relaxed) {
                        let input_down = capture::is_dismiss_input_down();
                        if pinned_at.elapsed() >= Duration::from_millis(250)
                            && input_down
                            && !prev_input_down
                        {
                            pinned_until_click = false;
                            if let Ok(mut st) = state_ref.lock() {
                                st.panel = None;
                                st.pinned = false;
                            }
                            notify_overlay_update();
                            prev_input_down = input_down;
                            continue;
                        }
                        prev_input_down = input_down;
                        continue;
                    }
                } else {
                    thread::sleep(Duration::from_millis(50));
                    if !force_scan.load(Ordering::Relaxed) {
                        continue;
                    }
                }

                // F7 pressed: clear any existing overlay first so it is not captured in OCR
                force_scan.store(false, Ordering::Relaxed);
                let was_visible = state_ref
                    .lock()
                    .map(|s| s.panel.is_some())
                    .unwrap_or(false);
                if was_visible {
                    if let Ok(mut st) = state_ref.lock() {
                        st.panel = None;
                        st.pinned = false;
                    }
                    notify_overlay_update();
                    thread::sleep(Duration::from_millis(40));
                }

                let cap = match capture::capture_primary_screen() {
                    Ok(c) => c,
                    Err(e) => {
                        eprintln!("[Captura] Error: {e}");
                        pinned_until_click = false;
                        continue;
                    }
                };

                let lines = match ocr::ocr_from_bgra(&cap.bgra, cap.width, cap.height) {
                    Ok(l) => l,
                    Err(e) => {
                        eprintln!("[OCR] Error: {e}");
                        pinned_until_click = false;
                        continue;
                    }
                };

                let (detected, league, age, updated_short) = {
                    let db_guard = db_ref.read().unwrap();
                    let pass1 = parser::detect_panel(&lines, &db_guard);

                    let (crop_x, crop_y, crop_r, crop_b) = if let Some(ref p1) = pass1 {
                        let min_row_x = p1.rows.iter().map(|r| r.x).min().unwrap_or(0);
                        let cx = (min_row_x - 60)
                            .min(p1.anchor_right_x - 620)
                            .max(0) as u32;
                        let cr = (p1.anchor_right_x + 48).min(cap.width as i32) as u32;
                        let cy = (p1.top_y - 160).max(0) as u32;
                        let last_bottom = p1
                            .rows
                            .last()
                            .map(|r| r.y + r.height)
                            .unwrap_or(p1.top_y + 200);
                        let cb = (last_bottom + 240).min(cap.height as i32) as u32;
                        (cx, cy, cr, cb)
                    } else {
                        // Fallback Pass 2 on left half of screen if Pass 1 missed the panel
                        (0, 0, (cap.width / 2).max(1), ((cap.height * 3) / 4).max(1))
                    };

                    let (pass2, pass3) = if crop_r > crop_x + 40 && crop_b > crop_y + 40 {
                        let cropped = capture::crop_and_upscale_2x(
                            &cap,
                            crop_x,
                            crop_y,
                            crop_r - crop_x,
                            crop_b - crop_y,
                        );
                        let p2 = if let Ok(crop_lines) =
                            ocr::ocr_from_bgra(&cropped.bgra, cropped.width, cropped.height)
                        {
                            let mapped: Vec<ocr::OcrLine> = crop_lines
                                .into_iter()
                                .map(|l| ocr::OcrLine {
                                    text: l.text,
                                    x: crop_x as i32 + (l.x / 2),
                                    y: crop_y as i32 + (l.y / 2),
                                    width: (l.width / 2).max(1),
                                    height: (l.height / 2).max(1),
                                })
                                .collect();
                            if debug_ocr {
                                println!("[Debug OCR Pass 2] {} líneas:", mapped.len());
                                for l in &mapped {
                                    println!("  [y={:<4}] {}", l.y, l.text);
                                }
                            }
                            parser::detect_panel(&mapped, &db_guard)
                        } else {
                            None
                        };

                        let hc = capture::to_high_contrast(&cropped);
                        let p3 = if let Ok(hc_lines) =
                            ocr::ocr_from_bgra(&hc.bgra, hc.width, hc.height)
                        {
                            let mapped: Vec<ocr::OcrLine> = hc_lines
                                .into_iter()
                                .map(|l| ocr::OcrLine {
                                    text: l.text,
                                    x: crop_x as i32 + (l.x / 2),
                                    y: crop_y as i32 + (l.y / 2),
                                    width: (l.width / 2).max(1),
                                    height: (l.height / 2).max(1),
                                })
                                .collect();
                            if debug_ocr {
                                println!("[Debug OCR Pass 3 HC] {} líneas:", mapped.len());
                                for l in &mapped {
                                    println!("  [y={:<4}] {}", l.y, l.text);
                                }
                            }
                            parser::detect_panel(&mapped, &db_guard)
                        } else {
                            None
                        };

                        (p2, p3)
                    } else {
                        (None, None)
                    };

                    (
                        parser::merge_panels(parser::merge_panels(pass1, pass2), pass3),
                        db_guard.cache.league.clone(),
                        db_guard.age_label(),
                        db_guard.updated_at_local_str(false),
                    )
                };

                if let Some(panel) = detected {
                    println!(
                        "[Scan] Detectadas {} filas (fijo hasta hacer clic o Esc):",
                        panel.rows.len()
                    );
                    for r in &panel.rows {
                        println!("  - {}x {} -> {:.1} ex", r.quantity, r.item_name, r.total_exalted);
                    }
                    pinned_until_click = true;
                    pinned_at = Instant::now();
                    prev_input_down = capture::is_dismiss_input_down();

                    if let Ok(mut st) = state_ref.lock() {
                        st.panel = Some(panel);
                        st.league = league;
                        st.cache_age = age;
                        st.last_updated = updated_short;
                        st.pinned = true;
                    }
                    notify_overlay_update();
                } else {
                    println!("[Scan] No se detectó el panel Runeshape Combinations.");
                    pinned_until_click = false;
                }
            }
        });
    }

    let shared = OverlayShared {
        state: overlay_state,
        force_scan_flag,
        force_refresh_flag,
        check_update_flag,
        offset_x: cfg.overlay_offset_x,
    };

    if let Err(e) = overlay::run_overlay_loop(shared, &cfg) {
        eprintln!("Error en overlay: {e}");
        std::process::exit(1);
    }
}
