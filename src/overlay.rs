use crate::config::{parse_hotkey, Config, ParsedHotkey};
use crate::parser::DetectedPanel;
use crate::prices::{format_price, format_unit_price};
use std::sync::{Arc, Mutex};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint,
    FillRect, InvalidateRect, RoundRect, SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, FF_DONTCARE, FW_BOLD, FW_SEMIBOLD, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
    VK_F10, VK_F7, VK_F9,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetSystemMetrics,
    PostQuitMessage, RegisterClassW, SetLayeredWindowAttributes, SetWindowPos, ShowWindow,
    TranslateMessage, HWND_TOPMOST, LWA_ALPHA, LWA_COLORKEY, MSG, SM_CXSCREEN, SWP_NOACTIVATE,
    SW_HIDE, SW_SHOWNOACTIVATE, WM_APP, WM_DESTROY, WM_HOTKEY, WM_PAINT, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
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

    let hk_scan = parse_hotkey(&bindings.scan).unwrap_or(ParsedHotkey {
        modifiers: 0,
        vk: VK_F7.0 as u32,
    });
    let hk_refresh = parse_hotkey(&bindings.refresh).unwrap_or(ParsedHotkey {
        modifiers: 0,
        vk: VK_F9.0 as u32,
    });
    let hk_update = parse_hotkey(&bindings.update).unwrap_or(ParsedHotkey {
        modifiers: 0,
        vk: VK_F10.0 as u32,
    });

    if let Err(e) = RegisterHotKey(
        hwnd,
        HOTKEY_SCAN_NOW,
        HOT_KEY_MODIFIERS(hk_scan.modifiers) | MOD_NOREPEAT,
        hk_scan.vk,
    ) {
        crate::gui::set_status_and_log(
            gui_state,
            crate::gui::StatusKind::Error,
            format!("{} ocupado por otro programa", bindings.scan),
            Some(format!("Aviso: {} no disponible ({e})", bindings.scan)),
        );
    }
    if let Err(e) = RegisterHotKey(
        hwnd,
        HOTKEY_REFRESH_PRICES,
        HOT_KEY_MODIFIERS(hk_refresh.modifiers) | MOD_NOREPEAT,
        hk_refresh.vk,
    ) {
        crate::gui::set_status_and_log(
            gui_state,
            crate::gui::StatusKind::Error,
            format!("{} ocupado por otro programa", bindings.refresh),
            Some(format!("Aviso: {} no disponible ({e})", bindings.refresh)),
        );
    }
    if let Err(e) = RegisterHotKey(
        hwnd,
        HOTKEY_CHECK_UPDATE,
        HOT_KEY_MODIFIERS(hk_update.modifiers) | MOD_NOREPEAT,
        hk_update.vk,
    ) {
        crate::gui::set_status_and_log(
            gui_state,
            crate::gui::StatusKind::Error,
            format!("{} ocupado por otro programa", bindings.update),
            Some(format!("Aviso: {} no disponible ({e})", bindings.update)),
        );
    }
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
    let (panel_opt, offset_x) = {
        let guard = OVERLAY_SHARED.lock().unwrap();
        let Some(shared) = guard.as_ref() else {
            return;
        };
        let st = shared.state.lock().unwrap();
        (st.panel.clone(), shared.offset_x)
    };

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
