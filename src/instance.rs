//! Serialize only the short interval between looking for the tray window
//! and registering a new one. A second launch is routed to the same UI thread.
use super::*;
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

pub struct Startup(HANDLE);

impl Startup {
    pub unsafe fn acquire() -> Option<Self> {
        let lock = CreateMutexW(
            std::ptr::null(),
            0,
            windows_sys::w!("Local\\Skysum.Startup"),
        );
        if lock.is_null() {
            return None;
        }
        match WaitForSingleObject(lock, 3000) {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Some(Self(lock)),
            _ => {
                CloseHandle(lock);
                None
            }
        }
    }
}

impl Drop for Startup {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}
