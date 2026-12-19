use std::sync::mpsc;
use std::time::Duration;

use windows::Win32::Foundation::{ERROR_TIMEOUT, PROPERTYKEY};
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::core::{Error, PCWSTR, PWSTR, Result, RuntimeType};
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

/// Keeps COM initialised on the current thread while it lives.
pub struct Com(());

impl Com {
    /// For threads that live long and wait on their own: COM sends any object that needs a
    /// single-threaded apartment to one it runs itself, so nothing has to pump messages here.
    pub fn init() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        Ok(Self(()))
    }

    /// For threads that call the shell directly, as `ShellExecuteEx` asks. The thread must either
    /// pump messages or be short-lived and never block waiting on others.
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

/// The result of a WinRT `operation`, or a timeout error after `timeout`.
pub fn finish<T: RuntimeType + 'static>(
    operation: IAsyncOperation<T>,
    timeout: Duration,
) -> Result<T> {
    let (done, finished) = mpsc::channel();
    // Windows calls it straight away if the operation has already completed.
    operation.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        let _ = done.send(());
        Ok(())
    }))?;
    if finished.recv_timeout(timeout).is_err() {
        let _ = operation.Cancel();
        return Err(Error::from(ERROR_TIMEOUT.to_hresult()));
    }
    operation.GetResults()
}

/// A string that COM allocated for us to free.
pub struct CoString(pub PWSTR);

impl CoString {
    pub fn as_pcwstr(&self) -> PCWSTR {
        PCWSTR(self.0.0)
    }

    pub fn text(&self) -> String {
        if self.0.is_null() {
            return String::new();
        }
        unsafe { self.0.to_string() }.unwrap_or_default()
    }

    /// The text, or `None` if it is empty.
    pub fn non_empty(&self) -> Option<String> {
        Some(self.text()).filter(|text| !text.is_empty())
    }
}

impl Drop for CoString {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.0 as *const _)) };
    }
}

/// A text property from a property store, or `None` if it is missing or empty.
pub fn string_property(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
    let mut value = unsafe { store.GetValue(key) }.ok()?;
    let text = unsafe { PropVariantToStringAlloc(&value) };
    let _ = unsafe { PropVariantClear(&mut value) };
    CoString(text.ok()?).non_empty()
}
