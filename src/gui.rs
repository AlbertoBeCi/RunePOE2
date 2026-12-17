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
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, LoadCursorW, LoadIconW, PostMessageW,
    PostQuitMessage, RegisterClassExW, SetCursor, ShowWindow, HICON, IDC_HAND, SW_SHOW, WM_APP,
    WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_SETCURSOR, WNDCLASSEXW, WS_CAPTION, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
};

pub const WM_APP_UPDATE_GUI: u32 = WM_APP + 10;

const WIN_W: i32 = 540;
const WIN_H: i32 = 560;
const RUMOURS_VISIBLE: usize = 6;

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
}

static GUI_SHARED: Mutex<Option<GuiShared>> = Mutex::new(None);
static GUI_HWND: Mutex<Option<isize>> = Mutex::new(None);
static HOVER_BTN: Mutex<Option<usize>> = Mutex::new(None);
static SHOW_RUMOURS: AtomicBool = AtomicBool::new(false);
static RUMOURS_SCROLL: Mutex<usize> = Mutex::new(0);

const BTN_RECTS: [(i32, i32, i32, i32, &str); 4] = [
    (18, 160, 140, 198, "Escanear (F7)"),
    (148, 160, 266, 198, "Precios (F9)"),
    (274, 160, 396, 198, "Update (F10)"),
    (404, 160, 506, 198, "Rumores"),
];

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
    for (idx, &(l, t, r, b, _)) in BTN_RECTS.iter().enumerate() {
        if x >= l && x <= r && y >= t && y <= b {
            return Some(idx);
        }
    }
    None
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
                                shared.force_scan_flag.store(true, Ordering::Relaxed);
                            }
                            1 => {
                                shared.force_refresh_flag.store(true, Ordering::Relaxed);
                            }
                            2 => {
                                shared.check_update_flag.store(true, Ordering::Relaxed);
                            }
                            3 => {
                                let prev = SHOW_RUMOURS.fetch_xor(true, Ordering::Relaxed);
                                if !prev {
                                    *RUMOURS_SCROLL.lock().unwrap() = 0;
                                }
                                let _ = InvalidateRect(hwnd, None, false);
                            }
                            _ => {}
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            if SHOW_RUMOURS.load(Ordering::Relaxed) {
                let delta = ((wparam.0 >> 16) as u16) as i16;
                let total = crate::rumours::EXPEDITION_RUMOURS.len();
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
        let rumours_active = SHOW_RUMOURS.load(Ordering::Relaxed);
        SelectObject(hdc, font_bold);
        for (idx, &(l, t, r, b, label)) in BTN_RECTS.iter().enumerate() {
            let is_hover = hover == Some(idx);
            let is_active = idx == 3 && rumours_active;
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
            draw_text_line(hdc, label, l + 10, t, r - 8, b);
        }

        // Results / Activity / Rumours panel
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
        if rumours_active {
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
