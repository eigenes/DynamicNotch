//! API keys in the Windows Credential Manager (encrypted per user by DPAPI).
//!
//! Each key is a generic credential named `DynamicNotch/<VAR>`, e.g.
//! `DynamicNotch/GEMINI_API_KEY`. The environment and `.env` files still
//! take priority (see [`crate::sys::dotenv::lookup`]).
//!
//! Values are never logged and never put into error messages.

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Security::Credentials::{
    CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
};

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::util::wide;

const PREFIX: &str = "DynamicNotch/";
const USER: &str = "DynamicNotch";
/// CRED_MAX_CREDENTIAL_BLOB_SIZE (5 * 512 bytes).
const MAX_BLOB: usize = 5 * 512;

fn target(var: &str) -> Vec<u16> {
    wide(&format!("{PREFIX}{var}"))
}

/// Recent lookups, so code that asks every frame (idle hints) does not hit
/// the Credential Manager each time. `set`/`delete` keep it current; keys
/// changed by another program show up after `CACHE_TTL`.
static CACHE: Mutex<Vec<(String, Option<String>, Instant)>> = Mutex::new(Vec::new());
const CACHE_TTL: Duration = Duration::from_secs(3);

fn cache_put(var: &str, v: Option<String>) {
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    c.retain(|(k, ..)| k != var);
    c.push((var.to_string(), v, Instant::now()));
}

/// The stored key for `var`, if any.
pub fn get(var: &str) -> Option<String> {
    {
        let c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, v, at)) = c.iter().find(|(k, ..)| k == var) {
            if at.elapsed() < CACHE_TTL {
                return v.clone();
            }
        }
    }
    let v = read(var);
    cache_put(var, v.clone());
    v
}

fn read(var: &str) -> Option<String> {
    let name = target(var);
    let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe {
        CredReadW(PCWSTR(name.as_ptr()), CRED_TYPE_GENERIC, None, &mut cred).ok()?;
        if cred.is_null() {
            return None;
        }
        let c = &*cred;
        // the blob is not NUL-terminated: read exactly CredentialBlobSize bytes
        let bytes = if c.CredentialBlob.is_null() || c.CredentialBlobSize == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
        };
        CredFree(cred as *const _);
        let v = String::from_utf8(bytes).ok()?.trim().to_string();
        (!v.is_empty()).then_some(v)
    }
}

/// Store (or replace) the key for `var`. The value is trimmed first; an
/// empty value removes the stored key instead.
pub fn set(var: &str, value: &str) -> Result<(), String> {
    let value = value.trim();
    if value.is_empty() {
        return delete(var);
    }
    if value.len() > MAX_BLOB {
        return Err("The key is too long to store.".into());
    }
    let mut name = target(var);
    let mut user = wide(USER);
    let mut blob = value.as_bytes().to_vec();
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(name.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: PWSTR(user.as_mut_ptr()),
        ..Default::default()
    };
    // name, user and blob stay alive until after the call
    let res = unsafe { CredWriteW(&cred, 0) };
    blob.fill(0);
    if res.is_ok() {
        cache_put(var, Some(value.to_string()));
    }
    res.map_err(|e| format!("Could not save the key in the Windows Credential Manager ({})", e.code()))
}

/// Remove the stored key for `var`. Removing a missing key is not an error.
pub fn delete(var: &str) -> Result<(), String> {
    let name = target(var);
    let res = unsafe { CredDeleteW(PCWSTR(name.as_ptr()), CRED_TYPE_GENERIC, None) };
    if res.is_ok() || res.as_ref().is_err_and(|e| e.code() == ERROR_NOT_FOUND.to_hresult()) {
        cache_put(var, None);
    }
    match res {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => Ok(()),
        Err(e) => Err(format!("Could not remove the key from the Windows Credential Manager ({})", e.code())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Touches the real Credential Manager: `cargo test secrets -- --ignored`.
    #[test]
    #[ignore]
    fn round_trip() {
        let var = "DYNAMIC_NOTCH_TEST_KEY_ROUND_TRIP";
        let _ = delete(var);
        assert_eq!(get(var), None);
        set(var, "  test-value-123 \n").unwrap();
        assert_eq!(get(var).as_deref(), Some("test-value-123"));
        set(var, "replaced").unwrap();
        assert_eq!(get(var).as_deref(), Some("replaced"));
        delete(var).unwrap();
        assert_eq!(get(var), None);
        delete(var).unwrap(); // missing is fine
        set(var, "x").unwrap();
        set(var, "   ").unwrap(); // empty = delete
        assert_eq!(get(var), None);
    }
}
