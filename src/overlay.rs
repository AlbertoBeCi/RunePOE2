use crate::config::{
    is_solo_modifier_vk, parse_gamepad_button, parse_hotkey, Config, ParsedHotkey,
};
use crate::parser::DetectedPanel;
use crate::prices::{format_price, format_unit_price};
use crate::temple_solver::TemplePlan;
use std::sync::{Arc, Mutex};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, Ellipse,
    EndPaint, FillRect, GetStockObject, InvalidateRect, LineTo, MoveToEx, RoundRect, SelectObject,
    SetBkMode, SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    DEFAULT_PITCH, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FF_DONTCARE,
    FW_BOLD, FW_SEMIBOLD, HOLLOW_BRUSH, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
    VK_F10, VK_F7, VK_F9,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetSystemMetrics,
    PostQuitMessage, RegisterClassW, SetLayeredWindowAttributes, SetWindowPos, ShowWindow,
    TranslateMessage, HWND_TOPMOST, LWA_ALPHA, LWA_COLORKEY, MSG, SM_CXSCREEN, SM_CYSCREEN,
    SWP_NOACTIVATE, SW_HIDE, SW_SHOWNOACTIVATE, WM_APP, WM_DESTROY, WM_HOTKEY, WM_PAINT,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

pub const WM_APP_UPDATE_OVERLAY: u32 = WM_APP + 1;
pub const WM_APP_QUIT: u32 = WM_APP + 2;
pub const WM_APP_RELOAD_HOTKEYS: u32 = WM_APP + 3;
pub const WM_APP_SUSPEND_HOTKEYS: u32 = WM_APP + 4;

const HOTKEY_SCAN_NOW: i32 = 1;
const HOTKEY_REFRESH_PRICES: i32 = 3;
const HOTKEY_QUIT: i32 = 4;
const HOTKEY_CHECK_UPDATE: i32 = 5;

// Non-black color key so dark text/borders are never punched through
const COLOR_KEY: u32 = 0x00030201; // BGR: R=1, G=2, B=3
const OVERLAY_WIDTH: i32 = 316;
const HEADER_HEIGHT: i32 = 28;

#[derive(Debug, Clone)]
pub struct OverlayState {
    pub panel: Option<DetectedPanel>,
    pub temple: Option<TemplePlan>,
    pub league: String,
    pub cache_age: String,
    pub last_updated: String,
    pub pinned: bool,
    pub primary_currency: String,
}

#[derive(Debug, Clone)]
pub struct HotkeyBindings {
    pub scan: String,
    pub refresh: String,
    pub update: String,
}

#[derive(Clone)]
pub struct OverlayShared {
    pub state: Arc<Mutex<OverlayState>>,
    pub force_scan_flag: Arc<std::sync::atomic::AtomicBool>,
    pub force_refresh_flag: Arc<std::sync::atomic::AtomicBool>,
    pub check_update_flag: Arc<std::sync::atomic::AtomicBool>,
    pub hotkeys: Arc<Mutex<HotkeyBindings>>,
    pub offset_x: i32,
}

static OVERLAY_SHARED: Mutex<Option<OverlayShared>> = Mutex::new(None);
static GUI_STATE_REF: Mutex<Option<Arc<Mutex<crate::gui::GuiState>>>> = Mutex::new(None);

fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

pub fn run_app_loop(
    shared: OverlayShared,
    gui_shared: crate::gui::GuiShared,
    config: &Config,
) -> Result<(), String> {
    let gui_state_ref = Arc::clone(&gui_shared.state);
    *GUI_STATE_REF.lock().unwrap() = Some(Arc::clone(&gui_state_ref));
    {
        let mut guard = OVERLAY_SHARED.lock().unwrap();
        *guard = Some(shared);
    }

    crate::gui::create_gui_window(gui_shared)?;

    unsafe {
        let hinstance = GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW: {e}"))?;
        let class_name = w!("RunePolleOverlayClass");

        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let ex_style =
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;

        let hwnd = CreateWindowExW(
            ex_style,
            class_name,
            w!("RunePolle Overlay"),
            WS_POPUP,
            100,
            100,
            OVERLAY_WIDTH,
            120,
            None,
            None,
            hinstance,
            None,
        )
        .map_err(|e| format!("CreateWindowExW failed: {e}"))?;

        SetLayeredWindowAttributes(hwnd, COLORREF(COLOR_KEY), config.overlay_alpha, LWA_COLORKEY | LWA_ALPHA)
            .map_err(|e| format!("SetLayeredWindowAttributes failed: {e}"))?;

        register_action_hotkeys(hwnd, &gui_state_ref);
        let _ = RegisterHotKey(
            hwnd,
            HOTKEY_QUIT,
            MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
            b'Q' as u32,
        );

        *OVERLAY_HWND.lock().unwrap() = Some(hwnd.0 as isize);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = UnregisterHotKey(hwnd, HOTKEY_SCAN_NOW);
        let _ = UnregisterHotKey(hwnd, HOTKEY_REFRESH_PRICES);
        let _ = UnregisterHotKey(hwnd, HOTKEY_CHECK_UPDATE);
        let _ = UnregisterHotKey(hwnd, HOTKEY_QUIT);
    }

    Ok(())
}

static OVERLAY_HWND: Mutex<Option<isize>> = Mutex::new(None);

pub fn notify_overlay_update() {
    if let Ok(guard) = OVERLAY_HWND.lock() {
        if let Some(raw) = *guard {
            let hwnd = HWND(raw as *mut _);
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                    hwnd,
                    WM_APP_UPDATE_OVERLAY,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}

pub fn request_overlay_quit() {
    if let Ok(guard) = OVERLAY_HWND.lock() {
        if let Some(raw) = *guard {
            let hwnd = HWND(raw as *mut _);
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                    hwnd,
                    WM_APP_QUIT,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}

pub fn notify_reload_hotkeys() {
    if let Ok(guard) = OVERLAY_HWND.lock() {
        if let Some(raw) = *guard {
            let hwnd = HWND(raw as *mut _);
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                    hwnd,
                    WM_APP_RELOAD_HOTKEYS,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}

pub fn notify_suspend_hotkeys() {
    if let Ok(guard) = OVERLAY_HWND.lock() {
        if let Some(raw) = *guard {
            let hwnd = HWND(raw as *mut _);
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                    hwnd,
                    WM_APP_SUSPEND_HOTKEYS,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}

unsafe fn unregister_action_hotkeys(hwnd: HWND) {
    let _ = UnregisterHotKey(hwnd, HOTKEY_SCAN_NOW);
    let _ = UnregisterHotKey(hwnd, HOTKEY_REFRESH_PRICES);
    let _ = UnregisterHotKey(hwnd, HOTKEY_CHECK_UPDATE);
}

unsafe fn register_action_hotkeys(hwnd: HWND, gui_state: &Arc<Mutex<crate::gui::GuiState>>) {
    unregister_action_hotkeys(hwnd);
    let bindings = {
        let guard = OVERLAY_SHARED.lock().unwrap();
        guard
            .as_ref()
            .and_then(|s| s.hotkeys.lock().ok().map(|b| b.clone()))
            .unwrap_or(HotkeyBindings {
                scan: "F7".to_string(),
                refresh: "F9".to_string(),
                update: "F10".to_string(),
            })
    };

    let register_one = |id: i32, spec: &str, default_vk: u32| {
        if parse_gamepad_button(spec).is_some() {
            return;
        }
        let hk = parse_hotkey(spec).unwrap_or(ParsedHotkey {
            modifiers: 0,
            vk: default_vk,
        });
        if hk.modifiers == 0 && is_solo_modifier_vk(hk.vk) {
            return;
        }
        if let Err(e) = RegisterHotKey(
            hwnd,
            id,
            HOT_KEY_MODIFIERS(hk.modifiers) | MOD_NOREPEAT,
            hk.vk,
        ) {
            crate::gui::set_status_and_log(
                gui_state,
                crate::gui::StatusKind::Error,
                format!("{spec} ocupado por otro programa"),
                Some(format!("Aviso: {spec} no disponible ({e})")),
            );
        }
    };

    register_one(HOTKEY_SCAN_NOW, &bindings.scan, VK_F7.0 as u32);
    register_one(HOTKEY_REFRESH_PRICES, &bindings.refresh, VK_F9.0 as u32);
    register_one(HOTKEY_CHECK_UPDATE, &bindings.update, VK_F10.0 as u32);
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_APP_UPDATE_OVERLAY => {
            reposition_and_show(hwnd);
            let _ = InvalidateRect(hwnd, None, true);
            LRESULT(0)
        }
        WM_APP_RELOAD_HOTKEYS => {
            if let Ok(guard) = GUI_STATE_REF.lock() {
                if let Some(gs) = guard.as_ref() {
                    register_action_hotkeys(hwnd, gs);
                }
            }
            LRESULT(0)
        }
        WM_APP_SUSPEND_HOTKEYS => {
            unregister_action_hotkeys(hwnd);
            LRESULT(0)
        }
        WM_APP_QUIT => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_HOTKEY => {
            let id = wparam.0 as i32;
            if let Ok(guard) = OVERLAY_SHARED.lock() {
                if let Some(shared) = guard.as_ref() {
                    match id {
                        HOTKEY_SCAN_NOW => {
                            shared
                                .force_scan_flag
                                .store(true, std::sync::atomic::Ordering::Relaxed);
                            println!("[Hotkey F7] Escaneando pantalla...");
                        }
                        HOTKEY_REFRESH_PRICES => {
                            shared
                                .force_refresh_flag
                                .store(true, std::sync::atomic::Ordering::Relaxed);
                            println!("[Hotkey F9] Actualizando precios desde poe.ninja...");
                        }
                        HOTKEY_CHECK_UPDATE => {
                            shared
                                .check_update_flag
                                .store(true, std::sync::atomic::Ordering::Relaxed);
                            println!("[Hotkey F10] Comprobando actualizaciones en GitHub...");
                        }
                        HOTKEY_QUIT => {
                            println!("[Hotkey Ctrl+Shift+Q] Cerrando RunePolle...");
                            PostQuitMessage(0);
                        }
                        _ => {}
                    }
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            paint_overlay(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn reposition_and_show(hwnd: HWND) {
    let (panel_opt, temple_opt, offset_x) = {
        let guard = OVERLAY_SHARED.lock().unwrap();
        let Some(shared) = guard.as_ref() else {
            return;
        };
        let st = shared.state.lock().unwrap();
        (st.panel.clone(), st.temple.clone(), shared.offset_x)
    };

    if temple_opt.is_some() {
        let screen_w = GetSystemMetrics(SM_CXSCREEN).max(800);
        let screen_h = GetSystemMetrics(SM_CYSCREEN).max(600);
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            screen_w,
            screen_h,
            SWP_NOACTIVATE,
        );
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        return;
    }

    let Some(panel) = panel_opt else {
        let _ = ShowWindow(hwnd, SW_HIDE);
        return;
    };

    if panel.rows.is_empty() {
        let _ = ShowWindow(hwnd, SW_HIDE);
        return;
    }

    let screen_w = GetSystemMetrics(SM_CXSCREEN).max(800);
    let top_y = (panel.top_y - HEADER_HEIGHT - 8).max(0);
    let last_row = panel.rows.last().unwrap();
    let bottom_y = (last_row.y + last_row.height + 36)
        .max(top_y + HEADER_HEIGHT + 16 + (panel.rows.len() as i32) * 42);
    let total_h = (bottom_y - top_y).max(74);

    let mut x = panel.anchor_right_x + offset_x;
    if x + OVERLAY_WIDTH > screen_w - 8 {
        x = (screen_w - OVERLAY_WIDTH - 8).max(0);
    }

    let _ = SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        x,
        top_y,
        OVERLAY_WIDTH,
        total_h,
        SWP_NOACTIVATE,
    );
    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
}

unsafe fn paint_overlay(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);

    let mut client = RECT::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut client);

    // Fill transparent color key background
    let key_brush = CreateSolidBrush(COLORREF(COLOR_KEY));
    FillRect(hdc, &client, key_brush);
    let _ = DeleteObject(key_brush);

    let state_opt = {
        let guard = OVERLAY_SHARED.lock().unwrap();
        guard
            .as_ref()
            .and_then(|s| s.state.lock().ok().map(|st| st.clone()))
    };

    let Some(state) = state_opt else {
        let _ = EndPaint(hwnd, &ps);
        return;
    };

    if let Some(plan) = state.temple {
        paint_temple_overlay(hdc, &client, &plan);
        let _ = EndPaint(hwnd, &ps);
        return;
    }

    let Some(panel) = state.panel else {
        let _ = EndPaint(hwnd, &ps);
        return;
    };

    let window_top_y = (panel.top_y - HEADER_HEIGHT - 8).max(0);

    let font_header = CreateFontW(
        15,
        0,
        0,
        0,
        FW_SEMIBOLD.0 as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET.0 as u32,
        OUT_DEFAULT_PRECIS.0 as u32,
        CLIP_DEFAULT_PRECIS.0 as u32,
        CLEARTYPE_QUALITY.0 as u32,
        (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
        w!("Segoe UI"),
    );

    let font_price = CreateFontW(
        17,
        0,
        0,
        0,
        FW_BOLD.0 as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET.0 as u32,
        OUT_DEFAULT_PRECIS.0 as u32,
        CLIP_DEFAULT_PRECIS.0 as u32,
        CLEARTYPE_QUALITY.0 as u32,
        (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
        w!("Segoe UI"),
    );

    SetBkMode(hdc, TRANSPARENT);

    // Draw header pill
    let bg_header = CreateSolidBrush(rgb(14, 16, 22));
    let pen_header = CreatePen(PS_SOLID, 1, rgb(92, 78, 52));
    let old_brush = SelectObject(hdc, bg_header);
    let old_pen = SelectObject(hdc, pen_header);
    let _ = RoundRect(hdc, 0, 0, OVERLAY_WIDTH - 2, HEADER_HEIGHT, 8, 8);
    SelectObject(hdc, old_brush);
    SelectObject(hdc, old_pen);
    let _ = DeleteObject(bg_header);
    let _ = DeleteObject(pen_header);

    let old_font = SelectObject(hdc, font_header);
    SetTextColor(hdc, rgb(212, 185, 130));
    let header_text = if state.pinned {
        format!(
            "RunePolle v{} · {} | Clic/Esc",
            crate::updater::CURRENT_VERSION,
            state.last_updated
        )
    } else {
        format!(
            "RunePolle v{} · {} | {}",
            crate::updater::CURRENT_VERSION,
            state.last_updated,
            state.league
        )
    };
    let mut header_rect = RECT {
        left: 10,
        top: 0,
        right: OVERLAY_WIDTH - 8,
        bottom: HEADER_HEIGHT,
    };
    let mut header_wide: Vec<u16> = header_text.encode_utf16().collect();
    DrawTextW(
        hdc,
        &mut header_wide,
        &mut header_rect,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );

    // Draw each row badge aligned to its Y coordinate (preventing overlap)
    SelectObject(hdc, font_price);
    let mut min_next_y = HEADER_HEIGHT + 4;
    for row in &panel.rows {
        let badge_h = (row.height + 12).clamp(26, 38);
        let row_center = row.y + (row.height / 2);
        let raw_y = row_center - window_top_y - (badge_h / 2);
        let local_y = raw_y.max(min_next_y);
        min_next_y = local_y + badge_h + 3;

        let (border_col, text_col) = if !row.has_price {
            (rgb(70, 74, 85), rgb(150, 155, 170))
        } else if row.is_best || row.total_divine >= 0.5 {
            (rgb(235, 192, 75), rgb(255, 220, 110))
        } else if row.total_exalted >= 10.0 {
            (rgb(75, 195, 120), rgb(130, 235, 165))
        } else if row.total_exalted >= 1.0 {
            (rgb(130, 130, 145), rgb(235, 235, 240))
        } else {
            (rgb(70, 74, 85), rgb(155, 160, 175))
        };

        let bg_row = CreateSolidBrush(rgb(18, 20, 26));
        let pen_row = CreatePen(PS_SOLID, if row.is_best { 2 } else { 1 }, border_col);
        let ob = SelectObject(hdc, bg_row);
        let op = SelectObject(hdc, pen_row);
        let _ = RoundRect(hdc, 0, local_y, OVERLAY_WIDTH - 2, local_y + badge_h, 8, 8);
        SelectObject(hdc, ob);
        SelectObject(hdc, op);
        let _ = DeleteObject(bg_row);
        let _ = DeleteObject(pen_row);

        let label = if !row.has_price {
            "Sin precio (poe.ninja)".to_string()
        } else {
            let price_str = format_price(
                row.total_divine,
                row.total_exalted,
                row.total_chaos,
                &state.primary_currency,
            );
            if row.quantity > 1 {
                let unit = format_unit_price(row.unit_exalted, row.unit_divine);
                if row.is_best {
                    format!("★ {price_str}  ({}x · {unit})", row.quantity)
                } else {
                    format!("{price_str}  ({}x · {unit})", row.quantity)
                }
            } else if row.is_best {
                format!("★ {price_str}")
            } else {
                price_str
            }
        };

        SetTextColor(hdc, text_col);
        let mut r_rect = RECT {
            left: 10,
            top: local_y,
            right: OVERLAY_WIDTH - 8,
            bottom: local_y + badge_h,
        };
        let mut wide: Vec<u16> = label.encode_utf16().collect();
        DrawTextW(
            hdc,
            &mut wide,
            &mut r_rect,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }

    SelectObject(hdc, old_font);
    let _ = DeleteObject(font_header);
    let _ = DeleteObject(font_price);
    let _ = EndPaint(hwnd, &ps);
}

unsafe fn paint_temple_overlay(hdc: windows::Win32::Graphics::Gdi::HDC, client: &RECT, plan: &TemplePlan) {
    let font_num = CreateFontW(
        20,
        0,
        0,
        0,
        FW_BOLD.0 as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET.0 as u32,
        OUT_DEFAULT_PRECIS.0 as u32,
        CLIP_DEFAULT_PRECIS.0 as u32,
        CLEARTYPE_QUALITY.0 as u32,
        (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
        w!("Segoe UI"),
    );
    let font_hdr = CreateFontW(
        16,
        0,
        0,
        0,
        FW_SEMIBOLD.0 as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET.0 as u32,
        OUT_DEFAULT_PRECIS.0 as u32,
        CLIP_DEFAULT_PRECIS.0 as u32,
        CLEARTYPE_QUALITY.0 as u32,
        (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
        w!("Segoe UI"),
    );

    SetBkMode(hdc, TRANSPARENT);
    let old_font = SelectObject(hdc, font_hdr);

    // Top-center status pill (placed below PoE 2's TEMPLE CONSOLE header)
    let cw = client.right - client.left;
    let pill_w = 540;
    let pill_x = (cw - pill_w) / 2;
    let bg_hdr = CreateSolidBrush(rgb(14, 16, 22));
    let pen_hdr = CreatePen(PS_SOLID, 2, rgb(235, 192, 75));
    let ob = SelectObject(hdc, bg_hdr);
    let op = SelectObject(hdc, pen_hdr);
    let _ = RoundRect(hdc, pill_x, 56, pill_x + pill_w, 90, 10, 10);
    SelectObject(hdc, ob);
    SelectObject(hdc, op);
    let _ = DeleteObject(bg_hdr);
    let _ = DeleteObject(pen_hdr);

    SetTextColor(hdc, rgb(255, 222, 115));
    let path_cnt = plan.steps.iter().filter(|s| !s.is_side_room).count();
    let side_cnt = plan.steps.iter().filter(|s| s.is_side_room).count();
    let hdr_str = if plan.remaining_steps_to_atziri == 0 {
        "RunePOE2 · ¡Ruta directa a Atziri conectada! | Esc cerrar".to_string()
    } else if plan.steps.is_empty() {
        format!(
            "RunePOE2 · Sin cartas compatibles ({} pasos a Atziri) | Esc cerrar",
            plan.remaining_steps_to_atziri
        )
    } else {
        format!(
            "RunePOE2 · {} Path (oro) · {} salas (cian) · {} pasos a Atziri | Esc cerrar",
            path_cnt, side_cnt, plan.remaining_steps_to_atziri
        )
    };
    let mut hdr_rect = RECT {
        left: pill_x + 12,
        top: 56,
        right: pill_x + pill_w - 12,
        bottom: 90,
    };
    let mut hdr_wide: Vec<u16> = hdr_str.encode_utf16().collect();
    DrawTextW(
        hdc,
        &mut hdr_wide,
        &mut hdr_rect,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );

    // Draw golden route polyline toward Atziri
    if plan.route_points.len() >= 2 {
        let route_pen = CreatePen(PS_SOLID, 4, rgb(250, 208, 72));
        let op = SelectObject(hdc, route_pen);
        let (x0, y0) = plan.route_points[0];
        let _ = MoveToEx(hdc, x0, y0, None);
        for &(px, py) in &plan.route_points[1..] {
            let _ = LineTo(hdc, px, py);
        }
        SelectObject(hdc, op);
        let _ = DeleteObject(route_pen);
    }

    // Draw target ring around Atziri
    if plan.atziri_x > 0 && plan.atziri_y > 0 {
        let hollow = GetStockObject(HOLLOW_BRUSH);
        let ring_pen = CreatePen(PS_SOLID, 3, rgb(255, 215, 85));
        let ob = SelectObject(hdc, hollow);
        let op = SelectObject(hdc, ring_pen);
        let _ = Ellipse(
            hdc,
            plan.atziri_x - 22,
            plan.atziri_y - 22,
            plan.atziri_x + 22,
            plan.atziri_y + 22,
        );
        SelectObject(hdc, ob);
        SelectObject(hdc, op);
        let _ = DeleteObject(ring_pen);
    }

    // Draw numbered step circles on the 9x9 grid AND next to matching Room Cards
    // Gold = Path highway cards, Cyan = non-blocking side Content Rooms
    SelectObject(hdc, font_num);
    for step in &plan.steps {
        let label = format!("{}", step.step_num);
        let (border_col, text_col, card_bg) = if step.is_side_room {
            (rgb(80, 210, 245), rgb(140, 235, 255), rgb(16, 30, 38))
        } else {
            (rgb(255, 215, 85), rgb(255, 225, 110), rgb(36, 30, 16))
        };

        // 1) Target tile badge on the 9x9 Temple grid
        let bg_tile = CreateSolidBrush(rgb(22, 24, 32));
        let pen_tile = CreatePen(PS_SOLID, 3, border_col);
        let ob = SelectObject(hdc, bg_tile);
        let op = SelectObject(hdc, pen_tile);
        let _ = Ellipse(
            hdc,
            step.target_x - 18,
            step.target_y - 18,
            step.target_x + 18,
            step.target_y + 18,
        );
        SelectObject(hdc, ob);
        SelectObject(hdc, op);
        let _ = DeleteObject(bg_tile);
        let _ = DeleteObject(pen_tile);

        SetTextColor(hdc, text_col);
        let mut tr = RECT {
            left: step.target_x - 18,
            top: step.target_y - 18,
            right: step.target_x + 18,
            bottom: step.target_y + 18,
        };
        let mut tw: Vec<u16> = label.encode_utf16().collect();
        DrawTextW(
            hdc,
            &mut tw,
            &mut tr,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );

        // 2) Matching card badge on the left Room Cards panel (offset clear of card diamond scan strip)
        let cx = step.card_x + 64;
        let cy = step.card_y;
        let bg_card = CreateSolidBrush(card_bg);
        let pen_card = CreatePen(PS_SOLID, 2, border_col);
        let ob = SelectObject(hdc, bg_card);
        let op = SelectObject(hdc, pen_card);
        let _ = RoundRect(hdc, cx - 22, cy - 16, cx + 22, cy + 16, 8, 8);
        SelectObject(hdc, ob);
        SelectObject(hdc, op);
        let _ = DeleteObject(bg_card);
        let _ = DeleteObject(pen_card);

        let mut cr = RECT {
            left: cx - 22,
            top: cy - 16,
            right: cx + 22,
            bottom: cy + 16,
        };
        let mut cw_txt: Vec<u16> = label.encode_utf16().collect();
        DrawTextW(
            hdc,
            &mut cw_txt,
            &mut cr,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }

    SelectObject(hdc, old_font);
    let _ = DeleteObject(font_num);
    let _ = DeleteObject(font_hdr);
}
