//! What saved passwords need from Windows (D-110): DPAPI to keep the
//! vault's key (only this Windows account can open it), Windows Hello to
//! ask the person before a password is shown or given out, and the
//! passkeys Windows keeps for sites.

use std::path::Path;
use super::super::{Passkey, Verified};
use windows::core::{HSTRING, PCWSTR};
use windows_future::{AsyncOperationCompletedHandler, AsyncStatus, IAsyncOperation};
use windows::Security::Credentials::UI::{UserConsentVerificationResult, UserConsentVerifier};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Networking::WindowsWebServices::{WEBAUTHN_CREDENTIAL_DETAILS_LIST, WEBAUTHN_GET_CREDENTIALS_OPTIONS};
use windows::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
use winit::window::Window;

/// Mixed into what DPAPI seals for the vault, so that a blob of ours is not
/// one any other program of this account would open by accident.
const ENTROPY: &[u8] = b"SKANPro saved passwords (D-110)";

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr() as *mut u8 }
}

/// What DPAPI hands back, copied out and freed.
unsafe fn taken(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    unsafe {
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData.cast())));
        bytes
    }
}

fn protect(data: &[u8], entropy: Option<&[u8]>) -> Option<Vec<u8>> {
    let input = blob(data);
    let extra = entropy.map(blob);
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: the blobs point at slices that outlive the call; DPAPI
    // allocates `out` with LocalAlloc, which `taken` frees.
    unsafe {
        CryptProtectData(&input, PCWSTR::null(), extra.as_ref().map(|e| e as *const _), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        Some(taken(out))
    }
}

/// Open a DPAPI blob sealed for this Windows account.
pub fn unprotect(sealed: &[u8], entropy: Option<&[u8]>) -> Option<Vec<u8>> {
    let input = blob(sealed);
    let extra = entropy.map(blob);
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: as in `protect`.
    unsafe {
        CryptUnprotectData(&input, None, extra.as_ref().map(|e| e as *const _), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        Some(taken(out))
    }
}

/// The vault's key, from its file beside the vault: sealed by DPAPI for
/// this account, so a copy of the profile on another account or another
/// computer opens nothing.
pub fn load_vault_key(file: &Path) -> Option<[u8; 32]> {
    let sealed = std::fs::read(file).ok()?;
    unprotect(&sealed, Some(ENTROPY))?.try_into().ok()
}

pub fn store_vault_key(file: &Path, key: &[u8; 32]) -> Result<(), String> {
    let sealed = protect(key, Some(ENTROPY)).ok_or("DPAPI would not seal the key")?;
    skanpro_core::paths::write_atomic(file, &sealed).map_err(|e| e.to_string())
}

/// What other browsers' keys need: DPAPI without our entropy.
pub struct SystemKeys;

impl skanpro_core::import::Keys for SystemKeys {
    fn unprotect(&self, blob: &[u8]) -> Option<Vec<u8>> {
        unprotect(blob, None)
    }
    fn safe_storage(&self, _service: &str, _account: &str) -> Option<Vec<u8>> {
        None
    }
}

/// Ask the person to show it is them, with Windows Hello (PIN, face or
/// finger), over the window. `done` runs on some thread once they have.
pub fn verify(window: &Window, message: &str, done: Box<dyn FnOnce(Verified) + Send>) {
    let Some(hwnd) = super::hwnd_of(window) else {
        done(Verified::Unavailable);
        return;
    };
    let asked = (|| -> windows::core::Result<IAsyncOperation<UserConsentVerificationResult>> {
        let interop = windows::core::factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
        // SAFETY: the window is ours and alive for the dialog's life.
        unsafe { interop.RequestVerificationForWindowAsync(hwnd, &HSTRING::from(message)) }
    })();
    let operation = match asked {
        Ok(op) => op,
        Err(e) => {
            eprintln!("skanpro: Windows Hello could not be asked: {e}");
            done(Verified::Unavailable);
            return;
        }
    };
    let done = std::sync::Mutex::new(Some(done));
    let handler = AsyncOperationCompletedHandler::new(move |op: windows::core::Ref<IAsyncOperation<UserConsentVerificationResult>>, status| {
        let answer = match (status, op.as_ref().map(|op| op.GetResults())) {
            (AsyncStatus::Completed, Some(Ok(result))) => match result {
                UserConsentVerificationResult::Verified => Verified::Yes,
                UserConsentVerificationResult::DeviceNotPresent | UserConsentVerificationResult::NotConfiguredForUser | UserConsentVerificationResult::DisabledByPolicy => Verified::Unavailable,
                _ => Verified::No,
            },
            _ => Verified::No,
        };
        if let Some(done) = done.lock().ok().and_then(|mut d| d.take()) {
            done(answer);
        }
        Ok(())
    });
    if let Err(e) = operation.SetCompleted(&handler) {
        eprintln!("skanpro: Windows Hello's answer cannot be waited for: {e}");
    }
}

type GetList = unsafe extern "system" fn(*const WEBAUTHN_GET_CREDENTIALS_OPTIONS, *mut *mut WEBAUTHN_CREDENTIAL_DETAILS_LIST) -> windows::core::HRESULT;
type FreeList = unsafe extern "system" fn(*const WEBAUTHN_CREDENTIAL_DETAILS_LIST);
type Delete = unsafe extern "system" fn(u32, *const u8) -> windows::core::HRESULT;

/// A function of `webauthn.dll`, looked up when it is wanted: the list of
/// passkeys came with Windows 11 22H2, and naming it in the program's
/// imports would keep the program from starting on an older Windows.
fn webauthn<T>(name: &windows::core::PCSTR) -> Option<T> {
    // SAFETY: a system DLL from System32; the pointer is only turned into
    // the function type the header gives for that name.
    unsafe {
        let dll = LoadLibraryExW(windows::core::w!("webauthn.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let f = GetProcAddress(dll, *name)?;
        Some(std::mem::transmute_copy::<_, T>(&f))
    }
}

fn wide(p: PCWSTR) -> String {
    // SAFETY: Windows hands over nul-terminated strings or null.
    if p.is_null() { String::new() } else { unsafe { p.to_string().unwrap_or_default() } }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The passkeys on this computer. None where Windows cannot list them.
pub fn passkeys() -> Option<Vec<Passkey>> {
    let get: GetList = webauthn(&windows::core::s!("WebAuthNGetPlatformCredentialList"))?;
    let free: FreeList = webauthn(&windows::core::s!("WebAuthNFreePlatformCredentialList"))?;
    let options = WEBAUTHN_GET_CREDENTIALS_OPTIONS { dwVersion: 1, pwszRpId: PCWSTR::null(), bBrowserInPrivateMode: false.into() };
    let mut list: *mut WEBAUTHN_CREDENTIAL_DETAILS_LIST = std::ptr::null_mut();
    // SAFETY: as webauthn.h describes the call; the list is freed below.
    let result = unsafe { get(&options, &mut list) };
    if result.is_err() || list.is_null() {
        // NTE_NOT_FOUND: there are none.
        return (result.0 as u32 == 0x8009_0011).then(Vec::new);
    }
    let mut out = Vec::new();
    // SAFETY: Windows filled the list; every pointer in it is read while it lives.
    unsafe {
        let l = &*list;
        for i in 0..l.cCredentialDetails as usize {
            let d = &**l.ppCredentialDetails.add(i);
            let id = std::slice::from_raw_parts(d.pbCredentialID, d.cbCredentialID as usize);
            let (site, user, display) = (
                d.pRpInformation.as_ref().map(|rp| wide(rp.pwszId)).unwrap_or_default(),
                d.pUserInformation.as_ref().map(|u| wide(u.pwszName)).unwrap_or_default(),
                d.pUserInformation.as_ref().map(|u| wide(u.pwszDisplayName)).unwrap_or_default(),
            );
            out.push(Passkey { id: hex(id), site, user, display, removable: d.bRemovable.as_bool() });
        }
        free(list);
    }
    out.sort_by(|a, b| a.site.cmp(&b.site).then(a.user.cmp(&b.user)));
    Some(out)
}

/// Take a passkey off this computer, by its id as `passkeys` gave it.
pub fn delete_passkey(id: &str) -> bool {
    let bytes: Option<Vec<u8>> = (0..id.len()).step_by(2).map(|i| id.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok())).collect();
    let Some(bytes) = bytes.filter(|b| !b.is_empty() && id.len().is_multiple_of(2)) else { return false };
    let Some(delete) = webauthn::<Delete>(&windows::core::s!("WebAuthNDeletePlatformCredential")) else { return false };
    // SAFETY: a byte slice that outlives the call.
    unsafe { delete(bytes.len() as u32, bytes.as_ptr()).is_ok() }
}

/// Windows' own page for setting up Windows Hello (a PIN, a face, a
/// finger), for a person who has none yet.
pub fn open_hello_settings() {
    super::open_file(Path::new("ms-settings:signinoptions"));
}
