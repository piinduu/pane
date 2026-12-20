//! Choosing the default output device. Windows has no public API for it: Settings and the quick
//! settings use IPolicyConfig, as every app that switches outputs does.

use windows::Win32::Media::Audio::{ERole, eCommunications, eConsole, eMultimedia};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, PCWSTR, Result, interface};

const POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// Only `set_default_endpoint` is called: the methods before it hold its place in the table.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn get_mix_format(&self) -> HRESULT;
    fn get_device_format(&self) -> HRESULT;
    fn reset_device_format(&self) -> HRESULT;
    fn set_device_format(&self) -> HRESULT;
    fn get_processing_period(&self) -> HRESULT;
    fn set_processing_period(&self) -> HRESULT;
    fn get_share_mode(&self) -> HRESULT;
    fn set_share_mode(&self) -> HRESULT;
    fn get_property_value(&self) -> HRESULT;
    fn set_property_value(&self) -> HRESULT;
    fn set_default_endpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}

/// Makes the output device with this id the default for everything: apps, games and calls. Every
/// role is tried even if one fails, and the first error is returned. COM must be initialised on
/// the calling thread.
pub fn make_default(id: &str) -> Result<()> {
    let policy: IPolicyConfig =
        unsafe { CoCreateInstance(&POLICY_CONFIG_CLIENT, None, CLSCTX_ALL) }?;
    let id = HSTRING::from(id);
    [eConsole, eMultimedia, eCommunications]
        .into_iter()
        .map(|role| unsafe { policy.set_default_endpoint(PCWSTR(id.as_ptr()), role) }.ok())
        .fold(Ok(()), Result::and)
}
