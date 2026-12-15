use std::path::Path;
use windows::core::HSTRING;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::{OcrEngine, OcrResult};
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Storage::{FileAccessMode, StorageFile};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

#[derive(Debug, Clone)]
pub struct OcrLine {
    pub text: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl OcrLine {
    pub fn right_x(&self) -> i32 {
        self.x + self.width
    }
}

pub fn init_winrt() {
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
}

fn create_engine() -> Result<OcrEngine, String> {
    if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
        return Ok(engine);
    }
    if let Ok(en) = Language::CreateLanguage(&HSTRING::from("en-US")) {
        if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&en) {
            return Ok(engine);
        }
    }
    let langs = OcrEngine::AvailableRecognizerLanguages()
        .map_err(|e| format!("Failed to list OCR languages: {e}"))?;
    let count = langs.Size().unwrap_or(0);
    for i in 0..count {
        if let Ok(lang) = langs.GetAt(i) {
            if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                return Ok(engine);
            }
        }
    }
    Err("No Windows OCR recognizer languages available".to_string())
}

fn extract_lines(result: &OcrResult) -> Result<Vec<OcrLine>, String> {
    let lines = result
        .Lines()
        .map_err(|e| format!("Failed to read OCR lines: {e}"))?;
    let count = lines.Size().unwrap_or(0);
    let mut out = Vec::with_capacity(count as usize);

    for i in 0..count {
        let line = match lines.GetAt(i) {
            Ok(l) => l,
            Err(_) => continue,
        };
        let text = line.Text().map(|t| t.to_string_lossy()).unwrap_or_default();
        if text.trim().is_empty() {
            continue;
        }
        let words = match line.Words() {
            Ok(w) => w,
            Err(_) => continue,
        };
        let wcount = words.Size().unwrap_or(0);
        if wcount == 0 {
            continue;
        }

        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_r = f32::MIN;
        let mut max_b = f32::MIN;

        for j in 0..wcount {
            if let Ok(word) = words.GetAt(j) {
                if let Ok(rect) = word.BoundingRect() {
                    min_x = min_x.min(rect.X);
                    min_y = min_y.min(rect.Y);
                    max_r = max_r.max(rect.X + rect.Width);
                    max_b = max_b.max(rect.Y + rect.Height);
                }
            }
        }

        if min_x < f32::MAX {
            out.push(OcrLine {
                text,
                x: min_x.round() as i32,
                y: min_y.round() as i32,
                width: (max_r - min_x).round().max(1.0) as i32,
                height: (max_b - min_y).round().max(1.0) as i32,
            });
        }
    }

    Ok(out)
}

pub fn ocr_from_bgra(bgra: &[u8], width: u32, height: u32) -> Result<Vec<OcrLine>, String> {
    init_winrt();
    let buffer = CryptographicBuffer::CreateFromByteArray(bgra)
        .map_err(|e| format!("CryptographicBuffer failed: {e}"))?;
    let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        width as i32,
        height as i32,
        BitmapAlphaMode::Ignore,
    )
    .map_err(|e| format!("SoftwareBitmap::CreateCopyWithAlphaFromBuffer failed: {e}"))?;

    let engine = create_engine()?;
    let async_op = engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| format!("RecognizeAsync failed: {e}"))?;
    let result = async_op
        .get()
        .map_err(|e| format!("OCR wait failed: {e}"))?;
    extract_lines(&result)
}

pub fn ocr_from_file(path: &Path) -> Result<Vec<OcrLine>, String> {
    init_winrt();
    let abs = std::fs::canonicalize(path)
        .map_err(|e| format!("Invalid image path {}: {e}", path.display()))?;
    // Strip \\?\ prefix if present for StorageFile::GetFileFromPathAsync
    let abs_str = abs.to_string_lossy();
    let clean = abs_str.strip_prefix(r"\\?\").unwrap_or(&abs_str);

    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(clean))
        .map_err(|e| format!("GetFileFromPathAsync failed: {e}"))?
        .get()
        .map_err(|e| format!("GetFileFromPathAsync wait failed: {e}"))?;

    let stream = file
        .OpenAsync(FileAccessMode::Read)
        .map_err(|e| format!("OpenAsync failed: {e}"))?
        .get()
        .map_err(|e| format!("OpenAsync wait failed: {e}"))?;

    let decoder = BitmapDecoder::CreateAsync(&stream)
        .map_err(|e| format!("BitmapDecoder::CreateAsync failed: {e}"))?
        .get()
        .map_err(|e| format!("BitmapDecoder wait failed: {e}"))?;

    let bitmap = decoder
        .GetSoftwareBitmapAsync()
        .map_err(|e| format!("GetSoftwareBitmapAsync failed: {e}"))?
        .get()
        .map_err(|e| format!("GetSoftwareBitmapAsync wait failed: {e}"))?;

    let engine = create_engine()?;
    let result = engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| format!("RecognizeAsync failed: {e}"))?
        .get()
        .map_err(|e| format!("RecognizeAsync wait failed: {e}"))?;

    extract_lines(&result)
}
