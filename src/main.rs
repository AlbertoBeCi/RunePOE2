#![cfg_attr(not(test), windows_subsystem = "windows")]

mod capture;
mod config;
mod gui;
mod ocr;
mod overlay;
mod parser;
mod prices;
mod rumours;
mod runeshape_items;
mod temple_guide;
mod temple_solver;
mod temple_vision;
mod updater;

use crate::config::{cache_path, Config};
use crate::gui::{set_status_and_log, GuiShared, GuiState, StatusKind};
use crate::overlay::{notify_overlay_update, HotkeyBindings, OverlayShared, OverlayState};
use crate::prices::{format_price, format_unit_price, PriceDb};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};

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
    let is_cli = args.iter().any(|a| {
        matches!(
            a.as_str(),
            "--check-update" | "--refresh-only" | "--test-image" | "--test-temple"
        )
    });
    if is_cli {
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }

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

    if let Some(pos) = args.iter().position(|a| a == "--test-temple") {
        let Some(path_str) = args.get(pos + 1) else {
            eprintln!("Uso: runepolle --test-temple <ruta_imagen>");
            std::process::exit(1);
        };
        match temple_vision::analyze_temple_file(&PathBuf::from(path_str)) {
            Ok(plan) => {
                println!(
                    "[Templo] Atziri=({}, {}), pasos restantes={}, cartas recomendadas={}:",
                    plan.atziri_x,
                    plan.atziri_y,
                    plan.remaining_steps_to_atziri,
                    plan.steps.len()
                );
                for s in &plan.steps {
                    println!(
                        "  Paso {}: Carta #{} ({}) [{},{}] -> Casilla ({},{}) [{},{}]",
                        s.step_num,
                        s.card_slot + 1,
                        s.card_name,
                        s.card_x,
                        s.card_y,
                        s.target_u,
                        s.target_v,
                        s.target_x,
                        s.target_y
                    );
                }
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

    let shared_db = Arc::new(RwLock::new(db));
    let force_scan_flag = Arc::new(AtomicBool::new(false));
    let force_refresh_flag = Arc::new(AtomicBool::new(false));
    let check_update_flag = Arc::new(AtomicBool::new(false));

    let (init_league, init_age, init_updated_short, init_updated_full, init_count, init_rates) = {
        let g = shared_db.read().unwrap();
        (
            g.cache.league.clone(),
            g.age_label(),
            g.updated_at_local_str(false),
            g.updated_at_local_str(true),
            g.cache.items.len(),
            format!(
                "1 div = {:.1} ex · {:.1} c",
                g.cache.rates.exalted_per_divine, g.cache.rates.chaos_per_divine
            ),
        )
    };

    let overlay_state = Arc::new(Mutex::new(OverlayState {
        panel: None,
        temple: None,
        league: init_league.clone(),
        cache_age: init_age,
        last_updated: init_updated_short,
        pinned: false,
        primary_currency: cfg.primary_currency.clone(),
    }));

    let mut init_logs = VecDeque::new();
    init_logs.push_back(format!(
        "Iniciado v{} ({init_count} ítems de Runeshape)",
        updater::CURRENT_VERSION
    ));
    init_logs.push_back(format!(
        "Listo: pulsa {} con Runeshape Combinations abierto",
        cfg.hotkey_scan
    ));

    let gui_state = Arc::new(Mutex::new(GuiState {
        league: init_league,
        item_count: init_count,
        rates_text: init_rates,
        last_updated: init_updated_full,
        status_text: format!("Listo — pulsa {} para escanear", cfg.hotkey_scan),
        status_kind: StatusKind::Ready,
        last_rows: Vec::new(),
        logs: init_logs,
    }));

    let hotkeys = Arc::new(Mutex::new(HotkeyBindings {
        scan: cfg.hotkey_scan.clone(),
        refresh: cfg.hotkey_refresh.clone(),
        update: cfg.hotkey_update.clone(),
    }));
    let shared_cfg = Arc::new(Mutex::new(cfg.clone()));

    // Background price refresher & F10 update thread
    {
        let db_ref = Arc::clone(&shared_db);
        let state_ref = Arc::clone(&overlay_state);
        let gui_ref = Arc::clone(&gui_state);
        let force_ref = Arc::clone(&force_refresh_flag);
        let check_upd = Arc::clone(&check_update_flag);
        let cfg_clone = cfg.clone();

        thread::spawn(move || loop {
            thread::sleep(Duration::from_millis(500));
            if check_upd.swap(false, Ordering::Relaxed) {
                set_status_and_log(
                    &gui_ref,
                    StatusKind::Busy,
                    "Comprobando actualizaciones en GitHub...",
                    None,
                );
                match updater::check_and_apply_update(&cfg_clone.update_repo, true) {
                    Ok(true) => {
                        overlay::request_overlay_quit();
                        break;
                    }
                    Ok(false) => {
                        set_status_and_log(
                            &gui_ref,
                            StatusKind::Ready,
                            format!("Ya tienes la última versión (v{})", updater::CURRENT_VERSION),
                            Some(format!("Sin actualizaciones (v{} al día)", updater::CURRENT_VERSION)),
                        );
                    }
                    Err(e) => {
                        set_status_and_log(
                            &gui_ref,
                            StatusKind::Error,
                            "Error al comprobar actualización",
                            Some(format!("Update error: {e}")),
                        );
                    }
                }
            }
            let forced = force_ref.swap(false, Ordering::Relaxed);
            let stale = db_ref
                .read()
                .map(|d| d.is_stale(cfg_clone.refresh_interval_secs))
                .unwrap_or(true);

            if forced || stale {
                set_status_and_log(
                    &gui_ref,
                    StatusKind::Busy,
                    "Actualizando precios desde poe.ninja...",
                    None,
                );
                match prices::fetch_and_save(&cfg_clone.league, &cache_path()) {
                    Ok(cache) => {
                        let new_db = PriceDb::from_cache(cache);
                        let league = new_db.cache.league.clone();
                        let count = new_db.cache.items.len();
                        let age = new_db.age_label();
                        let updated_short = new_db.updated_at_local_str(false);
                        let updated_full = new_db.updated_at_local_str(true);
                        let rates_text = format!(
                            "1 div = {:.1} ex · {:.1} c",
                            new_db.cache.rates.exalted_per_divine,
                            new_db.cache.rates.chaos_per_divine
                        );
                        if let Ok(mut w) = db_ref.write() {
                            *w = new_db;
                        }
                        if let Ok(mut st) = state_ref.lock() {
                            st.league = league.clone();
                            st.cache_age = age;
                            st.last_updated = updated_short;
                        }
                        if let Ok(mut gst) = gui_ref.lock() {
                            gst.league = league.clone();
                            gst.item_count = count;
                            gst.rates_text = rates_text;
                            gst.last_updated = updated_full.clone();
                            gst.status_kind = StatusKind::Ready;
                            gst.status_text = format!("Precios actualizados ({count} ítems)");
                            gst.push_log(format!("Precios actualizados ({updated_full})"));
                        }
                        crate::gui::notify_gui_update();
                        notify_overlay_update();
                    }
                    Err(e) => {
                        set_status_and_log(
                            &gui_ref,
                            StatusKind::Error,
                            "Error al actualizar poe.ninja",
                            Some(format!("Error poe.ninja: {e}")),
                        );
                    }
                }
            }
        });
    }

    // On-demand screen capture + OCR scanner thread (only scans when hotkey/button is pressed)
    {
        let db_ref = Arc::clone(&shared_db);
        let state_ref = Arc::clone(&overlay_state);
        let gui_ref = Arc::clone(&gui_state);
        let force_scan = Arc::clone(&force_scan_flag);
        let force_refresh = Arc::clone(&force_refresh_flag);
        let check_update = Arc::clone(&check_update_flag);
        let hotkeys_ref = Arc::clone(&hotkeys);
        let debug_ocr = cfg.debug_ocr;
        let primary_currency = cfg.primary_currency.clone();

        thread::spawn(move || {
            ocr::init_winrt();
            let mut pinned_until_click = false;
            let mut pinned_is_temple = false;
            let mut pinned_at = Instant::now();
            let mut prev_input_down = false;
            let mut prev_lbutton_down = false;
            let mut last_card_ys: Vec<i32> = Vec::new();
            let mut pending_card_check_at: Option<Instant> = None;
            let mut prev_mods = capture::modifier_states();
            let mut prev_pad = capture::gamepad_buttons_mask();

            loop {
                let cur_mods = capture::modifier_states();
                let cur_pad = capture::gamepad_buttons_mask();
                let newly_pad = cur_pad & !prev_pad;

                if gui::capturing_slot().is_some() {
                    if newly_pad != 0 {
                        if let Some(name) = config::gamepad_button_to_name(newly_pad) {
                            gui::complete_external_capture(name.to_string());
                        }
                    }
                } else {
                    let hk = hotkeys_ref.lock().unwrap().clone();
                    let check_binding = |spec: &str, flag: &Arc<AtomicBool>| {
                        if let Some(mask) = config::parse_gamepad_button(spec) {
                            if (newly_pad & mask) != 0 {
                                flag.store(true, Ordering::Relaxed);
                            }
                            return;
                        }
                        if let Some(parsed) = config::parse_hotkey(spec) {
                            if parsed.modifiers == 0 && config::is_solo_modifier_vk(parsed.vk) {
                                let fired = match parsed.vk {
                                    0x11 => cur_mods.0 && !prev_mods.0 && !cur_mods.1 && !cur_mods.2,
                                    0x12 => cur_mods.1 && !prev_mods.1 && !cur_mods.0 && !cur_mods.2,
                                    0x10 => cur_mods.2 && !prev_mods.2 && !cur_mods.0 && !cur_mods.1,
                                    _ => false,
                                };
                                if fired {
                                    flag.store(true, Ordering::Relaxed);
                                }
                            }
                        }
                    };
                    check_binding(&hk.scan, &force_scan);
                    check_binding(&hk.refresh, &force_refresh);
                    check_binding(&hk.update, &check_update);
                }

                prev_mods = cur_mods;
                prev_pad = cur_pad;

                if pinned_until_click {
                    thread::sleep(Duration::from_millis(30));
                    if !force_scan.load(Ordering::Relaxed) {
                        let input_down = if pinned_is_temple {
                            capture::is_escape_down()
                        } else {
                            capture::is_dismiss_input_down()
                        };
                        if pinned_at.elapsed() >= Duration::from_millis(250)
                            && input_down
                            && !prev_input_down
                        {
                            pinned_until_click = false;
                            pinned_is_temple = false;
                            pending_card_check_at = None;
                            last_card_ys.clear();
                            if let Ok(mut st) = state_ref.lock() {
                                st.panel = None;
                                st.temple = None;
                                st.pinned = false;
                            }
                            notify_overlay_update();
                            set_status_and_log(
                                &gui_ref,
                                StatusKind::Ready,
                                "Overlay cerrado — pulsa F7 para escanear",
                                None,
                            );
                            prev_input_down = input_down;
                            continue;
                        }
                        prev_input_down = input_down;

                        // While pinned in Temple mode, check the left card strip shortly after a mouse click
                        // so badges move smoothly as PoE 2 re-centers the remaining Room Cards.
                        let mut auto_rescan = false;
                        if pinned_is_temple {
                            let lb_down = capture::is_lbutton_down();
                            if !lb_down
                                && prev_lbutton_down
                                && pinned_at.elapsed() >= Duration::from_millis(250)
                            {
                                pending_card_check_at =
                                    Some(Instant::now() + Duration::from_millis(260));
                            }
                            prev_lbutton_down = lb_down;

                            if let Some(due) = pending_card_check_at {
                                if Instant::now() >= due {
                                    pending_card_check_at = None;
                                    let (sw, sh) = unsafe {
                                        (
                                            windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
                                                windows::Win32::UI::WindowsAndMessaging::SM_CXSCREEN,
                                            )
                                            .max(1) as u32,
                                            windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
                                                windows::Win32::UI::WindowsAndMessaging::SM_CYSCREEN,
                                            )
                                            .max(1) as u32,
                                        )
                                    };
                                    let (rx, ry, rw, rh) =
                                        temple_vision::card_diamond_strip_rect(sw, sh);
                                    if let Ok(strip) = capture::capture_region_bgra(rx, ry, rw, rh) {
                                        let cur_ys = temple_vision::detect_card_ys_in_strip(
                                            &strip.bgra,
                                            strip.width,
                                            strip.height,
                                            sh,
                                            ry,
                                        );
                                        if temple_vision::card_ys_changed(&last_card_ys, &cur_ys) {
                                            auto_rescan = true;
                                        }
                                    }
                                }
                            }
                        } else {
                            prev_lbutton_down = false;
                            pending_card_check_at = None;
                        }

                        if !auto_rescan {
                            continue;
                        }
                        // Fall through to re-scan the Temple screen cleanly
                    }
                } else {
                    thread::sleep(Duration::from_millis(50));
                    if !force_scan.load(Ordering::Relaxed) {
                        continue;
                    }
                }

                // F7 pressed: clear any existing overlay first so it is not captured in OCR
                force_scan.store(false, Ordering::Relaxed);
                set_status_and_log(
                    &gui_ref,
                    StatusKind::Busy,
                    "Analizando pantalla (OCR)...",
                    None,
                );
                let was_visible = state_ref
                    .lock()
                    .map(|s| s.panel.is_some() || s.temple.is_some())
                    .unwrap_or(false);
                if was_visible {
                    if let Ok(mut st) = state_ref.lock() {
                        st.panel = None;
                        st.temple = None;
                        st.pinned = false;
                    }
                    notify_overlay_update();
                    thread::sleep(Duration::from_millis(40));
                }

                let cap = match capture::capture_primary_screen() {
                    Ok(c) => c,
                    Err(e) => {
                        set_status_and_log(
                            &gui_ref,
                            StatusKind::Error,
                            "Error al capturar pantalla",
                            Some(format!("Captura error: {e}")),
                        );
                        pinned_until_click = false;
                        continue;
                    }
                };

                let lines = match ocr::ocr_from_bgra(&cap.bgra, cap.width, cap.height) {
                    Ok(l) => l,
                    Err(e) => {
                        set_status_and_log(
                            &gui_ref,
                            StatusKind::Error,
                            "Error en Windows OCR",
                            Some(format!("OCR error: {e}")),
                        );
                        pinned_until_click = false;
                        continue;
                    }
                };

                if temple_vision::is_temple_console(&lines) {
                    if let Some(plan) =
                        temple_vision::analyze_temple_bgra(&cap.bgra, cap.width, cap.height, &lines)
                    {
                        let mut summary_rows: Vec<String> = if plan.steps.is_empty() {
                            vec![format!(
                                "Sin cartas compatibles para avanzar (faltan {} pasos hasta Atziri)",
                                plan.remaining_steps_to_atziri
                            )]
                        } else {
                            plan.steps
                                .iter()
                                .map(|s| {
                                    let kind_tag = if s.is_side_room { "Sala lateral" } else { "Camino" };
                                    format!(
                                        "{}. [{}] {} (Carta #{}) -> Casilla ({},{})",
                                        s.step_num,
                                        kind_tag,
                                        s.card_name,
                                        s.card_slot + 1,
                                        s.target_u,
                                        s.target_v
                                    )
                                })
                                .collect()
                        };
                        for tip in &plan.synergy_tips {
                            summary_rows.push(format!("• {tip}"));
                        }
                        let rem = plan.remaining_steps_to_atziri;
                        let placed = plan.steps.len();

                        pinned_until_click = true;
                        pinned_is_temple = true;
                        pinned_at = Instant::now();
                        prev_input_down = capture::is_escape_down();
                        prev_lbutton_down = capture::is_lbutton_down();
                        pending_card_check_at = None;
                        let (rx, ry, rw, rh) =
                            temple_vision::card_diamond_strip_rect(cap.width, cap.height);
                        let mut strip_buf =
                            vec![0u8; (rw as usize) * (rh as usize) * 4];
                        let full_stride = (cap.width as usize) * 4;
                        let strip_stride = (rw as usize) * 4;
                        for row in 0..rh as usize {
                            let src_off = ((ry as usize) + row) * full_stride + (rx as usize) * 4;
                            let dst_off = row * strip_stride;
                            if src_off + strip_stride <= cap.bgra.len() {
                                strip_buf[dst_off..dst_off + strip_stride]
                                    .copy_from_slice(&cap.bgra[src_off..src_off + strip_stride]);
                            }
                        }
                        last_card_ys = temple_vision::detect_card_ys_in_strip(
                            &strip_buf,
                            rw as u32,
                            rh as u32,
                            cap.height,
                            ry,
                        );

                        if let Ok(mut st) = state_ref.lock() {
                            st.panel = None;
                            st.temple = Some(plan);
                            st.pinned = true;
                        }
                        notify_overlay_update();

                        if let Ok(mut gst) = gui_ref.lock() {
                            gst.last_rows = summary_rows;
                            gst.status_kind = StatusKind::Ready;
                            gst.status_text = if placed == 0 {
                                format!("Templo: ninguna Path en mano avanza ({rem} pasos)")
                            } else {
                                format!("Templo: {placed} pasos listos ({rem} restantes a Atziri)")
                            };
                            gst.push_log(format!("Templo analizado ({rem} pasos a Atziri)"));
                        }
                        crate::gui::notify_gui_update();
                        continue;
                    }
                }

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
                    let summary_rows: Vec<String> = panel
                        .rows
                        .iter()
                        .map(|r| {
                            let p = if r.has_price {
                                format_price(
                                    r.total_divine,
                                    r.total_exalted,
                                    r.total_chaos,
                                    &primary_currency,
                                )
                            } else {
                                "Sin precio".to_string()
                            };
                            let tag = if r.is_best { " [BEST]" } else { "" };
                            format!("{}x {} -> {}{}", r.quantity, r.item_name, p, tag)
                        })
                        .collect();
                    let n = panel.rows.len();

                    pinned_until_click = true;
                    pinned_is_temple = false;
                    pinned_at = Instant::now();
                    prev_input_down = capture::is_dismiss_input_down();

                    if let Ok(mut st) = state_ref.lock() {
                        st.panel = Some(panel);
                        st.temple = None;
                        st.league = league;
                        st.cache_age = age;
                        st.last_updated = updated_short;
                        st.pinned = true;
                    }
                    notify_overlay_update();

                    if let Ok(mut gst) = gui_ref.lock() {
                        gst.last_rows = summary_rows;
                        gst.status_kind = StatusKind::Ready;
                        gst.status_text = format!("{n} filas detectadas (fijo hasta clic/Esc)");
                        gst.push_log(format!("F7: detectadas {n} filas"));
                    }
                    crate::gui::notify_gui_update();
                } else {
                    pinned_until_click = false;
                    pinned_is_temple = false;
                    set_status_and_log(
                        &gui_ref,
                        StatusKind::Error,
                        "No se detectó Runeshape Combinations",
                        Some("F7: panel no encontrado en pantalla".to_string()),
                    );
                }
            }
        });
    }

    let shared = OverlayShared {
        state: overlay_state,
        force_scan_flag: Arc::clone(&force_scan_flag),
        force_refresh_flag: Arc::clone(&force_refresh_flag),
        check_update_flag: Arc::clone(&check_update_flag),
        hotkeys: Arc::clone(&hotkeys),
        offset_x: cfg.overlay_offset_x,
    };

    let gui_shared = GuiShared {
        state: gui_state,
        force_scan_flag,
        force_refresh_flag,
        check_update_flag,
        hotkeys,
        config: shared_cfg,
    };

    if let Err(e) = overlay::run_app_loop(shared, gui_shared, &cfg) {
        eprintln!("Error en UI/overlay: {e}");
        std::process::exit(1);
    }
}
