use crate::config::{format_hotkey, Config};
use crate::overlay::HotkeyBindings;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, InvalidateRect,
    RoundRect, SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, FF_DONTCARE, FW_BOLD, FW_NORMAL, FW_SEMIBOLD, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
    PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, LoadCursorW, LoadIconW, PostMessageW,
    PostQuitMessage, RegisterClassExW, SetCursor, ShowWindow, HICON, IDC_HAND, SW_SHOW, WM_APP,
    WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_PAINT, WM_SETCURSOR, WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSEXW, WS_CAPTION,
    WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
};

pub const WM_APP_UPDATE_GUI: u32 = WM_APP + 10;

const WIN_W: i32 = 640;
const WIN_H: i32 = 560;
const RUMOURS_VISIBLE: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Main,
    Rumours,
    TempleGuide,
    Hotkeys,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Ready,
    Busy,
    Error,
}

#[derive(Debug, Clone)]
pub struct GuiState {
    pub league: String,
    pub item_count: usize,
    pub rates_text: String,
    pub last_updated: String,
    pub status_text: String,
    pub status_kind: StatusKind,
    pub last_rows: Vec<String>,
    pub logs: VecDeque<String>,
}

impl GuiState {
    pub fn push_log(&mut self, msg: impl Into<String>) {
        if self.logs.len() >= 12 {
            self.logs.pop_front();
        }
        self.logs.push_back(msg.into());
    }
}

#[derive(Clone)]
pub struct GuiShared {
    pub state: Arc<Mutex<GuiState>>,
    pub force_scan_flag: Arc<AtomicBool>,
    pub force_refresh_flag: Arc<AtomicBool>,
    pub check_update_flag: Arc<AtomicBool>,
    pub hotkeys: Arc<Mutex<HotkeyBindings>>,
    pub config: Arc<Mutex<Config>>,
}

static GUI_SHARED: Mutex<Option<GuiShared>> = Mutex::new(None);
static GUI_HWND: Mutex<Option<isize>> = Mutex::new(None);
static HOVER_BTN: Mutex<Option<usize>> = Mutex::new(None);
static ACTIVE_TAB: Mutex<ActiveTab> = Mutex::new(ActiveTab::Main);
static RUMOURS_SCROLL: Mutex<usize> = Mutex::new(0);
static CAPTURING_SLOT: Mutex<Option<usize>> = Mutex::new(None);
static PENDING_MOD_VK: Mutex<Option<u32>> = Mutex::new(None);

const BTN_RECTS: [(i32, i32, i32, i32); 6] = [
    (18, 160, 134, 198),
    (142, 160, 254, 198),
    (262, 160, 374, 198),
    (382, 160, 456, 198),
    (464, 160, 534, 198),
    (542, 160, 614, 198),
];

const HOTKEY_CHANGE_RECTS: [(i32, i32, i32, i32); 3] = [
    (360, 256, 540, 290),
    (360, 304, 540, 338),
    (360, 352, 540, 386),
];
const HOTKEY_RESET_RECT: (i32, i32, i32, i32) = (30, 410, 290, 444);

fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

pub fn notify_gui_update() {
    if let Ok(guard) = GUI_HWND.lock() {
        if let Some(raw) = *guard {
            let hwnd = HWND(raw as *mut _);
            unsafe {
                let _ = PostMessageW(hwnd, WM_APP_UPDATE_GUI, WPARAM(0), LPARAM(0));
            }
        }
    }
}

pub fn set_status_and_log(
    state: &Arc<Mutex<GuiState>>,
    kind: StatusKind,
    status: impl Into<String>,
    log_msg: Option<String>,
) {
    if let Ok(mut st) = state.lock() {
        st.status_kind = kind;
        st.status_text = status.into();
        if let Some(m) = log_msg {
            st.push_log(m);
        }
    }
    notify_gui_update();
}

pub fn create_gui_window(shared: GuiShared) -> Result<(), String> {
    {
        let mut guard = GUI_SHARED.lock().unwrap();
        *guard = Some(shared);
    }

    unsafe {
        let hinstance = GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW: {e}"))?;
        let class_name = w!("RunePolleDashboardClass");

        let icon: HICON = LoadIconW(hinstance, PCWSTR(1 as *const u16)).unwrap_or_default();

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(gui_wnd_proc),
            hInstance: hinstance.into(),
            hIcon: icon,
            hIconSm: icon,
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let title = format!("RunePolle v{} — PoE 2 Expedition", crate::updater::CURRENT_VERSION);
        let title_wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();

        let hwnd = CreateWindowExW(
            Default::default(),
            class_name,
            PCWSTR(title_wide.as_ptr()),
            style,
            140,
            120,
            WIN_W,
            WIN_H,
            None,
            None,
            hinstance,
            None,
        )
        .map_err(|e| format!("CreateWindowExW (GUI) failed: {e}"))?;

        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );

        *GUI_HWND.lock().unwrap() = Some(hwnd.0 as isize);
        let _ = ShowWindow(hwnd, SW_SHOW);
    }

    Ok(())
}

fn hit_button(x: i32, y: i32) -> Option<usize> {
    for (idx, &(l, t, r, b)) in BTN_RECTS.iter().enumerate() {
        if x >= l && x <= r && y >= t && y <= b {
            return Some(idx);
        }
    }
    if *ACTIVE_TAB.lock().unwrap() == ActiveTab::Hotkeys {
        for (idx, &(l, t, r, b)) in HOTKEY_CHANGE_RECTS.iter().enumerate() {
            if x >= l && x <= r && y >= t && y <= b {
                return Some(10 + idx);
            }
        }
        let (rl, rt, rr, rb) = HOTKEY_RESET_RECT;
        if x >= rl && x <= rr && y >= rt && y <= rb {
            return Some(20);
        }
    }
    None
}

fn cancel_capture_if_active() {
    *PENDING_MOD_VK.lock().unwrap() = None;
    let mut cap = CAPTURING_SLOT.lock().unwrap();
    if cap.is_some() {
        *cap = None;
        crate::overlay::notify_reload_hotkeys();
    }
}

pub fn capturing_slot() -> Option<usize> {
    *CAPTURING_SLOT.lock().unwrap()
}

pub fn complete_external_capture(name: String) {
    let slot_opt = {
        let mut cap = CAPTURING_SLOT.lock().unwrap();
        let s = *cap;
        *cap = None;
        s
    };
    *PENDING_MOD_VK.lock().unwrap() = None;
    if let Some(slot) = slot_opt {
        apply_new_hotkey(slot, name);
        notify_gui_update();
    }
}

fn normalize_modifier_vk(vk: u32) -> Option<u32> {
    match vk {
        0xA2 | 0xA3 | 0x11 => Some(0x11), // Ctrl
        0xA4 | 0xA5 | 0x12 => Some(0x12), // Alt
        0xA0 | 0xA1 | 0x10 => Some(0x10), // Shift
        _ => None,
    }
}

fn apply_new_hotkey(slot: usize, key_name: String) {
    let shared_opt = GUI_SHARED.lock().unwrap().clone();
    let Some(shared) = shared_opt else {
        return;
    };

    let duplicate = {
        let hk = shared.hotkeys.lock().unwrap();
        let others = match slot {
            0 => [&hk.refresh, &hk.update],
            1 => [&hk.scan, &hk.update],
            _ => [&hk.scan, &hk.refresh],
        };
        others
            .iter()
            .any(|k| k.eq_ignore_ascii_case(&key_name))
    };

    if duplicate {
        set_status_and_log(
            &shared.state,
            StatusKind::Error,
            format!("La tecla {key_name} ya está en uso"),
            Some(format!("Tecla {key_name} duplicada — elige otra")),
        );
        crate::overlay::notify_reload_hotkeys();
        return;
    }

    {
        let mut hk = shared.hotkeys.lock().unwrap();
        match slot {
            0 => hk.scan = key_name.clone(),
            1 => hk.refresh = key_name.clone(),
            _ => hk.update = key_name.clone(),
        }
    }
    {
        let mut cfg = shared.config.lock().unwrap();
        match slot {
            0 => cfg.hotkey_scan = key_name.clone(),
            1 => cfg.hotkey_refresh = key_name.clone(),
            _ => cfg.hotkey_update = key_name.clone(),
        }
        let _ = cfg.save();
    }
    crate::overlay::notify_reload_hotkeys();

    let action = match slot {
        0 => "Escanear",
        1 => "Precios",
        _ => "Actualizar",
    };
    set_status_and_log(
        &shared.state,
        StatusKind::Ready,
        format!("{action} asignado a {key_name}"),
        Some(format!("Tecla {action} -> {key_name}")),
    );
}

unsafe extern "system" fn gui_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_APP_UPDATE_GUI => {
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SETCURSOR => {
            if let Ok(hover) = HOVER_BTN.lock() {
                if hover.is_some() {
                    if let Ok(hand) = LoadCursorW(None, IDC_HAND) {
                        SetCursor(hand);
                        return LRESULT(1);
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let new_hover = hit_button(x, y);
            let changed = {
                let mut h = HOVER_BTN.lock().unwrap();
                let c = *h != new_hover;
                *h = new_hover;
                c
            };
            if changed {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if let Some(idx) = hit_button(x, y) {
                if let Ok(guard) = GUI_SHARED.lock() {
                    if let Some(shared) = guard.as_ref() {
                        match idx {
                            0 => {
                                cancel_capture_if_active();
                                shared.force_scan_flag.store(true, Ordering::Relaxed);
                            }
                            1 => {
                                cancel_capture_if_active();
                                shared.force_refresh_flag.store(true, Ordering::Relaxed);
                            }
                            2 => {
                                cancel_capture_if_active();
                                shared.check_update_flag.store(true, Ordering::Relaxed);
                            }
                            3 => {
                                cancel_capture_if_active();
                                let mut tab = ACTIVE_TAB.lock().unwrap();
                                *tab = if *tab == ActiveTab::Rumours {
                                    ActiveTab::Main
                                } else {
                                    *RUMOURS_SCROLL.lock().unwrap() = 0;
                                    ActiveTab::Rumours
                                };
                                let _ = InvalidateRect(hwnd, None, false);
                            }
                            4 => {
                                cancel_capture_if_active();
                                let mut tab = ACTIVE_TAB.lock().unwrap();
                                *tab = if *tab == ActiveTab::TempleGuide {
                                    ActiveTab::Main
                                } else {
                                    *RUMOURS_SCROLL.lock().unwrap() = 0;
                                    ActiveTab::TempleGuide
                                };
                                let _ = InvalidateRect(hwnd, None, false);
                            }
                            5 => {
                                cancel_capture_if_active();
                                let mut tab = ACTIVE_TAB.lock().unwrap();
                                *tab = if *tab == ActiveTab::Hotkeys {
                                    ActiveTab::Main
                                } else {
                                    ActiveTab::Hotkeys
                                };
                                let _ = InvalidateRect(hwnd, None, false);
                            }
                            10..=12 => {
                                let slot = idx - 10;
                                *CAPTURING_SLOT.lock().unwrap() = Some(slot);
                                crate::overlay::notify_suspend_hotkeys();
                                let _ = InvalidateRect(hwnd, None, false);
                            }
                            20 => {
                                cancel_capture_if_active();
                                {
                                    let mut hk = shared.hotkeys.lock().unwrap();
                                    hk.scan = "F7".to_string();
                                    hk.refresh = "F9".to_string();
                                    hk.update = "F10".to_string();
                                }
                                {
                                    let mut cfg = shared.config.lock().unwrap();
                                    cfg.hotkey_scan = "F7".to_string();
                                    cfg.hotkey_refresh = "F9".to_string();
                                    cfg.hotkey_update = "F10".to_string();
                                    let _ = cfg.save();
                                }
                                crate::overlay::notify_reload_hotkeys();
                                set_status_and_log(
                                    &shared.state,
                                    StatusKind::Ready,
                                    "Teclas restauradas (F7 / F9 / F10)",
                                    Some("Teclas restauradas por defecto".to_string()),
                                );
                            }
                            _ => {}
                        }
                    }
                }
            } else {
                cancel_capture_if_active();
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let slot_opt = *CAPTURING_SLOT.lock().unwrap();
            if let Some(slot) = slot_opt {
                let vk = wparam.0 as u32;
                if let Some(mod_vk) = normalize_modifier_vk(vk) {
                    *PENDING_MOD_VK.lock().unwrap() = Some(mod_vk);
                    return LRESULT(0);
                }
                if matches!(vk, 0x5B..=0x5C) {
                    return LRESULT(0);
                }
                *PENDING_MOD_VK.lock().unwrap() = None;
                if vk == 0x1B {
                    // Escape cancels capture
                    *CAPTURING_SLOT.lock().unwrap() = None;
                    crate::overlay::notify_reload_hotkeys();
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
                let ctrl = (GetKeyState(0x11) as u16) & 0x8000 != 0;
                let alt = (GetKeyState(0x12) as u16) & 0x8000 != 0;
                let shift = (GetKeyState(0x10) as u16) & 0x8000 != 0;

                if let Some(name) = format_hotkey(ctrl, alt, shift, vk) {
                    *CAPTURING_SLOT.lock().unwrap() = None;
                    if name.eq_ignore_ascii_case("Ctrl+Shift+Q") {
                        if let Ok(guard) = GUI_SHARED.lock() {
                            if let Some(shared) = guard.as_ref() {
                                set_status_and_log(
                                    &shared.state,
                                    StatusKind::Error,
                                    "Ctrl+Shift+Q está reservado para salir",
                                    None,
                                );
                            }
                        }
                        crate::overlay::notify_reload_hotkeys();
                    } else {
                        apply_new_hotkey(slot, name);
                    }
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_KEYUP | WM_SYSKEYUP => {
            let slot_opt = *CAPTURING_SLOT.lock().unwrap();
            if let Some(slot) = slot_opt {
                if let Some(mod_vk) = normalize_modifier_vk(wparam.0 as u32) {
                    let pending = *PENDING_MOD_VK.lock().unwrap();
                    if pending == Some(mod_vk) {
                        *PENDING_MOD_VK.lock().unwrap() = None;
                        *CAPTURING_SLOT.lock().unwrap() = None;
                        let name = match mod_vk {
                            0x11 => "Ctrl",
                            0x12 => "Alt",
                            _ => "Shift",
                        };
                        apply_new_hotkey(slot, name.to_string());
                        let _ = InvalidateRect(hwnd, None, false);
                        return LRESULT(0);
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEWHEEL => {
            let tab = *ACTIVE_TAB.lock().unwrap();
            if tab == ActiveTab::Rumours || tab == ActiveTab::TempleGuide {
                let delta = ((wparam.0 >> 16) as u16) as i16;
                let total = if tab == ActiveTab::Rumours {
                    crate::rumours::EXPEDITION_RUMOURS.len()
                } else {
                    crate::temple_guide::TEMPLE_GUIDE.len()
                };
                let max_scroll = total.saturating_sub(RUMOURS_VISIBLE);
                let mut sc = RUMOURS_SCROLL.lock().unwrap();
                if delta < 0 {
                    *sc = (*sc + 2).min(max_scroll);
                } else if delta > 0 {
                    *sc = sc.saturating_sub(2);
                }
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            paint_gui(hwnd);
            LRESULT(0)
        }
        WM_CLOSE | WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn draw_text_line(hdc: windows::Win32::Graphics::Gdi::HDC, text: &str, l: i32, t: i32, r: i32, b: i32) {
    let mut rect = RECT {
        left: l,
        top: t,
        right: r,
        bottom: b,
    };
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    DrawTextW(
        hdc,
        &mut wide,
        &mut rect,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
    );
}

unsafe fn paint_gui(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc_screen = BeginPaint(hwnd, &mut ps);

    let mut client = RECT::default();
    let _ = GetClientRect(hwnd, &mut client);
    let cw = (client.right - client.left).max(1);
    let ch = (client.bottom - client.top).max(1);

    let hdc = CreateCompatibleDC(hdc_screen);
    let hbm = CreateCompatibleBitmap(hdc_screen, cw, ch);
    let old_bm = SelectObject(hdc, hbm);

    // Background
    let bg = CreateSolidBrush(rgb(16, 18, 24));
    FillRect(hdc, &client, bg);
    let _ = DeleteObject(bg);

    let state = {
        let guard = GUI_SHARED.lock().unwrap();
        guard
            .as_ref()
            .and_then(|s| s.state.lock().ok().map(|st| st.clone()))
    };
    let hover = *HOVER_BTN.lock().unwrap();

    let font_title = CreateFontW(
        24,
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
    let font_bold = CreateFontW(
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
    let font_body = CreateFontW(
        14,
        0,
        0,
        0,
        FW_NORMAL.0 as i32,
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
    let old_font = SelectObject(hdc, font_title);

    // Header Title
    SetTextColor(hdc, rgb(235, 198, 115));
    draw_text_line(hdc, "RunePolle", 18, 14, 220, 44);

    // Version badge
    let badge_bg = CreateSolidBrush(rgb(36, 32, 24));
    let badge_pen = CreatePen(PS_SOLID, 1, rgb(140, 112, 62));
    let ob = SelectObject(hdc, badge_bg);
    let op = SelectObject(hdc, badge_pen);
    let _ = RoundRect(hdc, 134, 18, 206, 40, 8, 8);
    SelectObject(hdc, ob);
    SelectObject(hdc, op);
    let _ = DeleteObject(badge_bg);
    let _ = DeleteObject(badge_pen);

    SelectObject(hdc, font_bold);
    SetTextColor(hdc, rgb(245, 215, 135));
    draw_text_line(
        hdc,
        &format!("v{}", crate::updater::CURRENT_VERSION),
        144,
        18,
        204,
        40,
    );

    if let Some(st) = state {
        SelectObject(hdc, font_body);
        SetTextColor(hdc, rgb(175, 182, 198));
        draw_text_line(
            hdc,
            &format!("{}  ·  {}", st.league, st.rates_text),
            18,
            44,
            cw - 18,
            66,
        );

        // Info card
        let card_bg = CreateSolidBrush(rgb(23, 26, 35));
        let card_pen = CreatePen(PS_SOLID, 1, rgb(52, 58, 74));
        let ob = SelectObject(hdc, card_bg);
        let op = SelectObject(hdc, card_pen);
        let _ = RoundRect(hdc, 18, 74, cw - 18, 146, 10, 10);
        SelectObject(hdc, ob);
        SelectObject(hdc, op);
        let _ = DeleteObject(card_bg);
        let _ = DeleteObject(card_pen);

        SelectObject(hdc, font_bold);
        SetTextColor(hdc, rgb(225, 228, 236));
        draw_text_line(
            hdc,
            &format!("{} ítems  ·  Act.: {}", st.item_count, st.last_updated),
            30,
            82,
            cw - 30,
            106,
        );

        let status_col = match st.status_kind {
            StatusKind::Ready => rgb(115, 225, 155),
            StatusKind::Busy => rgb(245, 200, 90),
            StatusKind::Error => rgb(240, 110, 110),
        };
        let dot_brush = CreateSolidBrush(status_col);
        let dot_pen = CreatePen(PS_SOLID, 1, status_col);
        let ob = SelectObject(hdc, dot_brush);
        let op = SelectObject(hdc, dot_pen);
        let _ = RoundRect(hdc, 30, 118, 40, 128, 10, 10);
        SelectObject(hdc, ob);
        SelectObject(hdc, op);
        let _ = DeleteObject(dot_brush);
        let _ = DeleteObject(dot_pen);

        SelectObject(hdc, font_body);
        SetTextColor(hdc, status_col);
        draw_text_line(hdc, &st.status_text, 48, 111, cw - 30, 136);

        // Action buttons
        let active_tab = *ACTIVE_TAB.lock().unwrap();
        let capturing_slot = *CAPTURING_SLOT.lock().unwrap();
        let hk = {
            let guard = GUI_SHARED.lock().unwrap();
            guard
                .as_ref()
                .and_then(|s| s.hotkeys.lock().ok().map(|b| b.clone()))
                .unwrap_or(HotkeyBindings {
                    scan: "F7".to_string(),
                    refresh: "F9".to_string(),
                    update: "F10".to_string(),
                })
        };
        let btn_labels = [
            format!("Escanear ({})", hk.scan),
            format!("Precios ({})", hk.refresh),
            format!("Update ({})", hk.update),
            "Rumores".to_string(),
            "Templo".to_string(),
            "Teclas".to_string(),
        ];

        SelectObject(hdc, font_bold);
        for (idx, &(l, t, r, b)) in BTN_RECTS.iter().enumerate() {
            let is_hover = hover == Some(idx);
            let is_active = (idx == 3 && active_tab == ActiveTab::Rumours)
                || (idx == 4 && active_tab == ActiveTab::TempleGuide)
                || (idx == 5 && active_tab == ActiveTab::Hotkeys);
            let btn_bg = CreateSolidBrush(if is_hover || is_active {
                rgb(46, 40, 28)
            } else {
                rgb(28, 32, 42)
            });
            let btn_pen = CreatePen(
                PS_SOLID,
                1,
                if is_hover || is_active {
                    rgb(220, 180, 90)
                } else {
                    rgb(75, 82, 100)
                },
            );
            let ob = SelectObject(hdc, btn_bg);
            let op = SelectObject(hdc, btn_pen);
            let _ = RoundRect(hdc, l, t, r, b, 8, 8);
            SelectObject(hdc, ob);
            SelectObject(hdc, op);
            let _ = DeleteObject(btn_bg);
            let _ = DeleteObject(btn_pen);

            SetTextColor(
                hdc,
                if is_hover || is_active {
                    rgb(255, 225, 140)
                } else {
                    rgb(230, 232, 240)
                },
            );
            draw_text_line(hdc, &btn_labels[idx], l + 9, t, r - 6, b);
        }

        // Results / Activity / Rumours / Hotkeys panel
        let panel_bg = CreateSolidBrush(rgb(20, 23, 30));
        let panel_pen = CreatePen(PS_SOLID, 1, rgb(45, 50, 64));
        let ob = SelectObject(hdc, panel_bg);
        let op = SelectObject(hdc, panel_pen);
        let _ = RoundRect(hdc, 18, 212, cw - 18, ch - 40, 10, 10);
        SelectObject(hdc, ob);
        SelectObject(hdc, op);
        let _ = DeleteObject(panel_bg);
        let _ = DeleteObject(panel_pen);

        let mut y = 222;
        if active_tab == ActiveTab::Hotkeys {
            SelectObject(hdc, font_bold);
            SetTextColor(hdc, rgb(235, 198, 115));
            draw_text_line(
                hdc,
                "Configurar teclas (Teclado, Ctrl/Alt/Shift solos o botón de mando)",
                30,
                y,
                cw - 30,
                y + 22,
            );

            let rows = [
                ("Escanear Runeshape", &hk.scan),
                ("Actualizar precios (poe.ninja)", &hk.refresh),
                ("Buscar actualización (GitHub)", &hk.update),
            ];

            for (slot, (title, key_str)) in rows.iter().enumerate() {
                let (bl, bt, br, bb) = HOTKEY_CHANGE_RECTS[slot];
                let row_y = bt;

                SelectObject(hdc, font_body);
                SetTextColor(hdc, rgb(225, 228, 236));
                draw_text_line(hdc, title, 30, row_y, 240, bb);

                // Current key badge
                let pill_bg = CreateSolidBrush(rgb(32, 36, 48));
                let pill_pen = CreatePen(PS_SOLID, 1, rgb(95, 105, 128));
                let ob = SelectObject(hdc, pill_bg);
                let op = SelectObject(hdc, pill_pen);
                let _ = RoundRect(hdc, 246, row_y + 2, 352, bb - 2, 6, 6);
                SelectObject(hdc, ob);
                SelectObject(hdc, op);
                let _ = DeleteObject(pill_bg);
                let _ = DeleteObject(pill_pen);

                SelectObject(hdc, font_bold);
                SetTextColor(hdc, rgb(245, 215, 135));
                draw_text_line(hdc, key_str, 254, row_y + 2, 348, bb - 2);

                // Change button
                let is_cap = capturing_slot == Some(slot);
                let is_hov = hover == Some(10 + slot);
                let c_bg = CreateSolidBrush(if is_cap {
                    rgb(64, 52, 22)
                } else if is_hov {
                    rgb(44, 48, 60)
                } else {
                    rgb(28, 32, 42)
                });
                let c_pen = CreatePen(
                    PS_SOLID,
                    1,
                    if is_cap || is_hov {
                        rgb(235, 192, 75)
                    } else {
                        rgb(75, 82, 100)
                    },
                );
                let ob = SelectObject(hdc, c_bg);
                let op = SelectObject(hdc, c_pen);
                let _ = RoundRect(hdc, bl, bt, br, bb, 8, 8);
                SelectObject(hdc, ob);
                SelectObject(hdc, op);
                let _ = DeleteObject(c_bg);
                let _ = DeleteObject(c_pen);

                SetTextColor(
                    hdc,
                    if is_cap {
                        rgb(255, 225, 120)
                    } else {
                        rgb(230, 232, 240)
                    },
                );
                let cap_label = if is_cap {
                    "Pulsa tecla... (Esc)"
                } else {
                    "Cambiar tecla"
                };
                draw_text_line(hdc, cap_label, bl + 14, bt, br - 8, bb);
            }

            // Reset to defaults button
            let (rl, rt, rr, rb) = HOTKEY_RESET_RECT;
            let r_hov = hover == Some(20);
            let r_bg = CreateSolidBrush(if r_hov { rgb(46, 40, 28) } else { rgb(28, 32, 42) });
            let r_pen = CreatePen(
                PS_SOLID,
                1,
                if r_hov { rgb(220, 180, 90) } else { rgb(75, 82, 100) },
            );
            let ob = SelectObject(hdc, r_bg);
            let op = SelectObject(hdc, r_pen);
            let _ = RoundRect(hdc, rl, rt, rr, rb, 8, 8);
            SelectObject(hdc, ob);
            SelectObject(hdc, op);
            let _ = DeleteObject(r_bg);
            let _ = DeleteObject(r_pen);

            SelectObject(hdc, font_bold);
            SetTextColor(
                hdc,
                if r_hov { rgb(255, 225, 140) } else { rgb(210, 215, 226) },
            );
            draw_text_line(
                hdc,
                "Restaurar por defecto (F7 / F9 / F10)",
                rl + 12,
                rt,
                rr - 8,
                rb,
            );

            SelectObject(hdc, font_body);
            SetTextColor(hdc, rgb(135, 142, 158));
            draw_text_line(
                hdc,
                "Los cambios se guardan automáticamente en config.json.",
                30,
                460,
                cw - 30,
                484,
            );
        } else if active_tab == ActiveTab::TempleGuide {
            let list = crate::temple_guide::TEMPLE_GUIDE;
            let total = list.len();
            let scroll = (*RUMOURS_SCROLL.lock().unwrap()).min(total.saturating_sub(RUMOURS_VISIBLE));
            let end = (scroll + RUMOURS_VISIBLE).min(total);

            SelectObject(hdc, font_bold);
            SetTextColor(hdc, rgb(235, 198, 115));
            draw_text_line(
                hdc,
                &format!(
                    "Guía Templo Vaal (Alva / Atziri / Sinergias) [{}-{} de {} · rueda scroll]",
                    scroll + 1,
                    end,
                    total
                ),
                30,
                y,
                cw - 30,
                y + 20,
            );
            y += 24;

            for item in &list[scroll..end] {
                let (tag_bg_col, tag_txt_col) = match item.tag {
                    "ATZIRI" => (rgb(62, 50, 22), rgb(255, 220, 105)),
                    "REGLA" => (rgb(24, 42, 62), rgb(135, 200, 250)),
                    _ => (rgb(24, 52, 36), rgb(125, 235, 165)),
                };
                let pill_bg = CreateSolidBrush(tag_bg_col);
                let pill_pen = CreatePen(PS_SOLID, 1, tag_txt_col);
                let ob = SelectObject(hdc, pill_bg);
                let op = SelectObject(hdc, pill_pen);
                let _ = RoundRect(hdc, 30, y + 2, 86, y + 22, 6, 6);
                SelectObject(hdc, ob);
                SelectObject(hdc, op);
                let _ = DeleteObject(pill_bg);
                let _ = DeleteObject(pill_pen);

                SelectObject(hdc, font_bold);
                SetTextColor(hdc, tag_txt_col);
                draw_text_line(hdc, item.tag, 35, y + 1, 84, y + 22);

                SetTextColor(hdc, rgb(232, 234, 240));
                draw_text_line(hdc, item.title, 94, y, cw - 30, y + 20);

                SelectObject(hdc, font_body);
                SetTextColor(hdc, rgb(150, 158, 175));
                draw_text_line(hdc, item.detail, 94, y + 20, cw - 30, y + 38);

                y += 43;
            }
        } else if active_tab == ActiveTab::Rumours {
            let list = crate::rumours::EXPEDITION_RUMOURS;
            let total = list.len();
            let scroll = (*RUMOURS_SCROLL.lock().unwrap()).min(total.saturating_sub(RUMOURS_VISIBLE));
            let end = (scroll + RUMOURS_VISIBLE).min(total);

            SelectObject(hdc, font_bold);
            SetTextColor(hdc, rgb(235, 198, 115));
            draw_text_line(
                hdc,
                &format!(
                    "Rumores Expedition 1.0 (Mejor -> Peor) [{}-{} de {} · rueda scroll]",
                    scroll + 1,
                    end,
                    total
                ),
                30,
                y,
                cw - 30,
                y + 20,
            );
            y += 24;

            for item in &list[scroll..end] {
                let (tier_bg_col, tier_txt_col) = match item.tier {
                    "S+" | "S" => (rgb(62, 50, 22), rgb(255, 220, 105)),
                    "A" => (rgb(24, 52, 36), rgb(125, 235, 165)),
                    "B" => (rgb(24, 42, 62), rgb(135, 200, 250)),
                    _ => (rgb(38, 40, 48), rgb(165, 170, 185)),
                };

                let pill_bg = CreateSolidBrush(tier_bg_col);
                let pill_pen = CreatePen(PS_SOLID, 1, tier_txt_col);
                let ob = SelectObject(hdc, pill_bg);
                let op = SelectObject(hdc, pill_pen);
                let _ = RoundRect(hdc, 30, y + 2, 62, y + 22, 6, 6);
                SelectObject(hdc, ob);
                SelectObject(hdc, op);
                let _ = DeleteObject(pill_bg);
                let _ = DeleteObject(pill_pen);

                SelectObject(hdc, font_bold);
                SetTextColor(hdc, tier_txt_col);
                draw_text_line(hdc, item.tier, 36, y + 1, 60, y + 22);

                SetTextColor(hdc, rgb(232, 234, 240));
                draw_text_line(
                    hdc,
                    &format!("\"{}\"  —  {}", item.rumour, item.zone),
                    70,
                    y,
                    cw - 30,
                    y + 20,
                );

                SelectObject(hdc, font_body);
                SetTextColor(hdc, rgb(150, 158, 175));
                draw_text_line(hdc, item.summary, 70, y + 20, cw - 30, y + 38);

                y += 43;
            }
        } else {
            if !st.last_rows.is_empty() {
                SelectObject(hdc, font_bold);
                SetTextColor(hdc, rgb(235, 198, 115));
                draw_text_line(hdc, "Último escaneo (Runeshape):", 30, y, cw - 30, y + 20);
                y += 22;

                SelectObject(hdc, font_body);
                for line in st.last_rows.iter().take(6) {
                    let is_best = line.contains("[BEST]");
                    SetTextColor(
                        hdc,
                        if is_best {
                            rgb(255, 220, 110)
                        } else {
                            rgb(210, 215, 226)
                        },
                    );
                    draw_text_line(hdc, line, 30, y, cw - 30, y + 18);
                    y += 19;
                }
                y += 8;
            }

            if y < ch - 65 {
                SelectObject(hdc, font_bold);
                SetTextColor(hdc, rgb(160, 168, 184));
                draw_text_line(hdc, "Actividad reciente:", 30, y, cw - 30, y + 20);
                y += 22;

                SelectObject(hdc, font_body);
                SetTextColor(hdc, rgb(140, 148, 164));
                for log in st.logs.iter().rev() {
                    if y + 18 > ch - 46 {
                        break;
                    }
                    draw_text_line(hdc, log, 30, y, cw - 30, y + 18);
                    y += 18;
                }
            }
        }
    }

    // Footer
    SelectObject(hdc, font_body);
    SetTextColor(hdc, rgb(115, 122, 138));
    draw_text_line(
        hdc,
        "PoE 2 en Ventana sin bordes · Ctrl+Shift+Q salir · AlbertoBeCi/RunePOE2",
        18,
        ch - 32,
        cw - 18,
        ch - 10,
    );

    SelectObject(hdc, old_font);
    let _ = DeleteObject(font_title);
    let _ = DeleteObject(font_bold);
    let _ = DeleteObject(font_body);

    let _ = BitBlt(hdc_screen, 0, 0, cw, ch, hdc, 0, 0, SRCCOPY);
    SelectObject(hdc, old_bm);
    let _ = DeleteObject(hbm);
    let _ = DeleteDC(hdc);
    let _ = EndPaint(hwnd, &ps);
}
