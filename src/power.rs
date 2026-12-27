//! Request system availability without keeping the display lit or changing the power plan.
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    System::{
        Power::{
            PowerClearRequest, PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest,
        },
        Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0},
    },
};

// The request belongs to the handle, not a particular Tokio worker thread.
pub struct SystemRequired(OwnedHandle);

impl SystemRequired {
    pub fn acquire() -> Option<Self> {
        let mut reason: Vec<u16> = "Local Media · Воспроизведение видео по сети"
            .encode_utf16()
            .chain([0])
            .collect();
        let context = REASON_CONTEXT {
            Version: 0,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: reason.as_mut_ptr(),
            },
        };
        // The NUL-terminated reason lives through PowerCreateRequest. Take
        // ownership before setting the request so failures also close the handle.
        unsafe {
            let handle = PowerCreateRequest(&context);
            if handle.is_null() || handle == INVALID_HANDLE_VALUE {
                return None;
            }
            let owned = OwnedHandle::from_raw_handle(handle);
            if PowerSetRequest(handle, PowerRequestSystemRequired) == 0 {
                return None;
            }
            Some(Self(owned))
        }
    }
}

impl Drop for SystemRequired {
    fn drop(&mut self) {
        // Clear exactly the one successful request before OwnedHandle closes it.
        unsafe {
            PowerClearRequest(self.0.as_raw_handle(), PowerRequestSystemRequired);
        }
    }
}
