use std::mem::size_of;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetSystemMetrics, GetWindowTextW, SM_CXSCREEN, SM_CYSCREEN,
};

pub struct ScreenCapture {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

pub fn enable_per_monitor_dpi() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

pub fn modifier_states() -> (bool, bool, bool) {
    unsafe {
        let ctrl = (GetAsyncKeyState(0x11) as u16) & 0x8000 != 0;
        let alt = (GetAsyncKeyState(0x12) as u16) & 0x8000 != 0;
        let shift = (GetAsyncKeyState(0x10) as u16) & 0x8000 != 0;
        (ctrl, alt, shift)
    }
}

pub fn gamepad_buttons_mask() -> u16 {
    let mut mask = 0u16;
    unsafe {
        for user_index in 0..4u32 {
            let mut state = XINPUT_STATE::default();
            if XInputGetState(user_index, &mut state) == 0 {
                mask |= state.Gamepad.wButtons.0;
            }
        }
    }
    mask
}

pub fn is_escape_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16) & 0x8000 != 0 }
}

pub fn is_lbutton_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16) & 0x8000 != 0 }
}

pub fn is_dismiss_input_down() -> bool {
    unsafe {
        let l = (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16) & 0x8000 != 0;
        let r = (GetAsyncKeyState(VK_RBUTTON.0 as i32) as u16) & 0x8000 != 0;
        let m = (GetAsyncKeyState(VK_MBUTTON.0 as i32) as u16) & 0x8000 != 0;
        let esc = (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16) & 0x8000 != 0;
        l || r || m || esc || gamepad_buttons_mask() != 0
    }
}

#[allow(dead_code)]
pub fn is_poe2_foreground() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        let mut buf = [0u16; 256];
        let len = GetWindowTextW(hwnd, &mut buf);
        if len <= 0 {
            return false;
        }
        let title = String::from_utf16_lossy(&buf[..len as usize]).to_lowercase();
        title.contains("path of exile")
    }
}

pub fn capture_primary_screen() -> Result<ScreenCapture, String> {
    unsafe {
        let width = GetSystemMetrics(SM_CXSCREEN);
        let height = GetSystemMetrics(SM_CYSCREEN);
        if width <= 0 || height <= 0 {
            return Err("Invalid screen dimensions".to_string());
        }
        capture_region_bgra(0, 0, width, height)
    }
}

pub fn capture_region_bgra(x: i32, y: i32, width: i32, height: i32) -> Result<ScreenCapture, String> {
    unsafe {
        if width <= 0 || height <= 0 {
            return Err("Invalid capture dimensions".to_string());
        }

        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return Err("GetDC(None) failed".to_string());
        }

        let hdc_mem = CreateCompatibleDC(hdc_screen);
        if hdc_mem.is_invalid() {
            let _ = ReleaseDC(None, hdc_screen);
            return Err("CreateCompatibleDC failed".to_string());
        }

        let hbm = CreateCompatibleBitmap(hdc_screen, width, height);
        if hbm.is_invalid() {
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return Err("CreateCompatibleBitmap failed".to_string());
        }

        let old = SelectObject(hdc_mem, hbm);
        let blt_res = BitBlt(hdc_mem, 0, 0, width, height, hdc_screen, x, y, SRCCOPY);
        if blt_res.is_err() {
            SelectObject(hdc_mem, old);
            let _ = DeleteObject(hbm);
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return Err("BitBlt failed".to_string());
        }

        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = width;
        bmi.bmiHeader.biHeight = -height; // Top-down DIB
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;

        let mut bgra = vec![0u8; (width as usize) * (height as usize) * 4];
        let lines = GetDIBits(
            hdc_mem,
            hbm,
            0,
            height as u32,
            Some(bgra.as_mut_ptr() as *mut _),
            &mut bmi,
            DIB_RGB_COLORS,
        );

        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbm);
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);

        if lines == 0 {
            return Err("GetDIBits returned 0 scanlines".to_string());
        }

        Ok(ScreenCapture {
            width: width as u32,
            height: height as u32,
            bgra,
        })
    }
}

pub fn crop_and_upscale_2x(cap: &ScreenCapture, x: u32, y: u32, w: u32, h: u32) -> ScreenCapture {
    let x0 = x.min(cap.width.saturating_sub(1));
    let y0 = y.min(cap.height.saturating_sub(1));
    let cw = w.min(cap.width - x0).max(1);
    let ch = h.min(cap.height - y0).max(1);

    let out_w = cw * 2;
    let out_h = ch * 2;
    let mut out = vec![0u8; (out_w as usize) * (out_h as usize) * 4];
    let stride = (cap.width as usize) * 4;
    let out_stride = (out_w as usize) * 4;

    for dy in 0..out_h {
        let sy_f = (dy as f32) * 0.5;
        let sy0 = (sy_f.floor() as u32).min(ch - 1);
        let sy1 = (sy0 + 1).min(ch - 1);
        let wy1 = sy_f - (sy0 as f32);
        let wy0 = 1.0 - wy1;

        let row0 = ((y0 + sy0) as usize) * stride;
        let row1 = ((y0 + sy1) as usize) * stride;
        let dst_row = (dy as usize) * out_stride;

        for dx in 0..out_w {
            let sx_f = (dx as f32) * 0.5;
            let sx0 = (sx_f.floor() as u32).min(cw - 1);
            let sx1 = (sx0 + 1).min(cw - 1);
            let wx1 = sx_f - (sx0 as f32);
            let wx0 = 1.0 - wx1;

            let i00 = row0 + ((x0 + sx0) as usize) * 4;
            let i10 = row0 + ((x0 + sx1) as usize) * 4;
            let i01 = row1 + ((x0 + sx0) as usize) * 4;
            let i11 = row1 + ((x0 + sx1) as usize) * 4;

            let w00 = wx0 * wy0;
            let w10 = wx1 * wy0;
            let w01 = wx0 * wy1;
            let w11 = wx1 * wy1;

            let di = dst_row + (dx as usize) * 4;
            for c in 0..4 {
                let v = (cap.bgra[i00 + c] as f32) * w00
                    + (cap.bgra[i10 + c] as f32) * w10
                    + (cap.bgra[i01 + c] as f32) * w01
                    + (cap.bgra[i11 + c] as f32) * w11;
                out[di + c] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    ScreenCapture {
        width: out_w,
        height: out_h,
        bgra: out,
    }
}

/// Converts a BGRA capture into high-contrast black-on-white grayscale
/// tailored for dark ink on Runeshape parchment.
pub fn to_high_contrast(cap: &ScreenCapture) -> ScreenCapture {
    let mut out = vec![0u8; cap.bgra.len()];
    for (src, dst) in cap.bgra.chunks_exact(4).zip(out.chunks_exact_mut(4)) {
        let lum = (29 * (src[0] as i32) + 150 * (src[1] as i32) + 77 * (src[2] as i32)) >> 8;
        let v = ((lum - 55) * 3).clamp(0, 255) as u8;
        dst[0] = v;
        dst[1] = v;
        dst[2] = v;
        dst[3] = 255;
    }
    ScreenCapture {
        width: cap.width,
        height: cap.height,
        bgra: out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crop_and_upscale_2x_bilinear_and_clamp() {
        // 2x2 BGRA image: [0, 100] on top row, [200, 200] on bottom row
        let bgra = vec![
            0, 0, 0, 255, 100, 100, 100, 255, // row 0
            200, 200, 200, 255, 200, 200, 200, 255, // row 1
        ];
        let cap = ScreenCapture {
            width: 2,
            height: 2,
            bgra,
        };
        let out = crop_and_upscale_2x(&cap, 0, 0, 10, 10);
        assert_eq!(out.width, 4);
        assert_eq!(out.height, 4);
        assert_eq!(out.bgra.len(), 4 * 4 * 4);
        // Top-left pixel (0,0) -> 0
        assert_eq!(out.bgra[0], 0);
        // (dx=1, dy=0) -> midpoint between 0 and 100 = 50
        assert_eq!(out.bgra[4], 50);
        // (dx=0, dy=1) -> midpoint between 0 and 200 = 100
        assert_eq!(out.bgra[4 * 4], 100);
    }

    #[test]
    fn test_to_high_contrast() {
        let cap = ScreenCapture {
            width: 2,
            height: 1,
            bgra: vec![20, 20, 20, 255, 200, 200, 200, 255],
        };
        let hc = to_high_contrast(&cap);
        assert_eq!(hc.bgra[0], 0); // dark ink -> pure black
        assert_eq!(hc.bgra[4], 255); // parchment -> pure white
    }
}
