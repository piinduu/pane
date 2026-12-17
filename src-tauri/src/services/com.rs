use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize,
};
use windows::core::Result;

/// Keeps COM initialised on the current thread while it lives.
pub struct Com(());

impl Com {
    /// For threads that live long and wait on their own: COM sends any object that needs a
    /// single-threaded apartment to one it runs itself, so nothing has to pump messages here.
    pub fn init() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        Ok(Self(()))
    }

    /// For short-lived threads that call the shell directly, as `ShellExecuteEx` asks. The
    /// thread must not block waiting on others while it lives, because it pumps no messages.
    pub fn init_single_threaded() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
        Ok(Self(()))
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}
