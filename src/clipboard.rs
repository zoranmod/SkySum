//! Explicit copy/paste only. Never poll or retain raw clipboard contents.
use super::*;
const TEXT: u32 = 13; // CF_UNICODETEXT
struct Clipboard;
impl Clipboard {
    unsafe fn open(h: HWND) -> Result<Self, Problem> {
        if OpenClipboard(h) == 0 {
            Err(Problem::Clipboard)
        } else {
            Ok(Self)
        }
    }
}
impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

pub unsafe fn read(h: HWND) -> Result<String, Problem> {
    let _clipboard = Clipboard::open(h)?;
    let data = GetClipboardData(TEXT);
    if data.is_null() {
        return Err(Problem::Paste);
    }
    let n = (GlobalSize(data) / size_of::<u16>()).min(paste::MAX_UNITS + 1);
    if n == 0 {
        return Err(Problem::Paste);
    }
    let ptr = GlobalLock(data).cast::<u16>();
    if ptr.is_null() {
        return Err(Problem::Clipboard);
    }
    // The borrowed data never leaves the lock and is bounded before decoding.
    let parsed = paste::unicode(std::slice::from_raw_parts(ptr, n));
    GlobalUnlock(data);
    parsed
}

pub unsafe fn write(h: HWND, value: &str) -> Result<(), Problem> {
    let data = wide(value);
    let _clipboard = Clipboard::open(h)?;
    let block = GlobalAlloc(GMEM_MOVEABLE, data.len() * size_of::<u16>());
    if block.is_null() {
        return Err(Problem::Clipboard);
    }
    let ptr = GlobalLock(block).cast::<u16>();
    if !ptr.is_null() {
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
        GlobalUnlock(block);
        if EmptyClipboard() != 0 && !SetClipboardData(TEXT, block).is_null() {
            return Ok(()); // The system owns the block now.
        }
    }
    GlobalFree(block);
    Err(Problem::Clipboard)
}
