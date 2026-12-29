//! Keeps what belongs to work away from others: the token in the Credential Manager of Windows, and the data on disk
//! encrypted for the Windows account of the user (DPAPI). Another account or another computer cannot read either.

use crate::error::{AppError, AppResult};
use std::sync::{Mutex, MutexGuard, PoisonError};
use windows::Win32::Foundation::{ERROR_NOT_FOUND, HLOCAL, LocalFree};
use windows::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW,
};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::core::{Error, HSTRING, PCWSTR, PWSTR};

/// A token, and the user name it was saved with.
#[derive(Clone, PartialEq, Eq)]
pub struct Login {
    pub user: String,
    pub token: String,
}

/// One at a time: the Credential Manager can lose what is saved while another thread saves or deletes something else.
fn alone() -> MutexGuard<'static, ()> {
    static BUSY: Mutex<()> = Mutex::new(());
    BUSY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The login saved as `target`, `None` when there is none.
pub fn login(target: &str) -> AppResult<Option<Login>> {
    let _alone = alone();
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: `found` takes the address of what Windows allocates; it is freed below.
    if let Err(e) = unsafe { CredReadW(&HSTRING::from(target), CRED_TYPE_GENERIC, None, &mut found) } {
        return if is_missing(&e) { Ok(None) } else { Err(failed(&e)) };
    }
    // SAFETY: the call above succeeded, so `found` points to a credential until `CredFree`. The blob has the size told
    // beside it, and is null only when that is 0. The user name is null or ends with a zero.
    let login = unsafe {
        let saved = &*found;
        let blob = match saved.CredentialBlob.is_null() {
            true => &[],
            false => std::slice::from_raw_parts(saved.CredentialBlob, saved.CredentialBlobSize as usize),
        };
        let units: Vec<u16> = blob
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        let user = match saved.UserName.is_null() {
            true => String::new(),
            false => saved.UserName.to_string().unwrap_or_default(),
        };
        let login = String::from_utf16(&units).ok().map(|token| Login { user, token });
        CredFree(found.cast());
        login
    };
    Ok(login.filter(|login| !login.token.is_empty()))
}

/// Saves `login` as `target`, in place of the one before.
pub fn save_login(target: &str, login: &Login) -> AppResult<()> {
    let name = HSTRING::from(target);
    let user = HSTRING::from(&login.user);
    let mut blob: Vec<u8> = login.token.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(name.as_ptr().cast_mut()),
        CredentialBlobSize: u32::try_from(blob.len()).map_err(AppError::internal)?,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: PWSTR(user.as_ptr().cast_mut()),
        ..Default::default()
    };
    let _alone = alone();
    // SAFETY: everything the credential points to lives until the end of this function, and Windows only reads it.
    unsafe { CredWriteW(&credential, 0) }.map_err(|e| failed(&e))
}

/// Deletes the login saved as `target`; fine when there is none.
pub fn forget_login(target: &str) -> AppResult<()> {
    let _alone = alone();
    // SAFETY: the name lives until the call returns.
    match unsafe { CredDeleteW(&HSTRING::from(target), CRED_TYPE_GENERIC, None) } {
        Err(e) if !is_missing(&e) => Err(failed(&e)),
        _ => Ok(()),
    }
}

/// `data`, readable only for this Windows account on this computer.
pub fn lock(data: &[u8]) -> AppResult<Vec<u8>> {
    let data = blob(data)?;
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: Windows reads `data`, which lives until the end of the function, and allocates `out`.
    unsafe {
        CryptProtectData(
            &data,
            PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
        .map_err(|e| failed(&e))?;
        Ok(taken(out))
    }
}

/// The data that `lock` was given.
pub fn unlock(locked: &[u8]) -> AppResult<Vec<u8>> {
    let locked = blob(locked)?;
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: Windows reads `locked`, which lives until the end of the function, and allocates `out`.
    unsafe {
        CryptUnprotectData(&locked, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            .map_err(|e| failed(&e))?;
        Ok(taken(out))
    }
}

/// Points to `data`; the calls above only read it.
fn blob(data: &[u8]) -> AppResult<CRYPT_INTEGER_BLOB> {
    Ok(CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(data.len()).map_err(AppError::internal)?,
        pbData: data.as_ptr().cast_mut(),
    })
}

/// Copies what Windows allocated and frees it.
///
/// # Safety
///
/// `out` was filled by `CryptProtectData` or `CryptUnprotectData` and not freed yet.
unsafe fn taken(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    if out.pbData.is_null() {
        return Vec::new();
    }
    // SAFETY: the caller vouches that `out` is an allocation of that size, which nobody uses after this.
    unsafe {
        let data = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData.cast())));
        data
    }
}

fn is_missing(e: &Error) -> bool {
    e.code() == ERROR_NOT_FOUND.to_hresult()
}

fn failed(e: &Error) -> AppError {
    AppError::internal(crate::i18n::tf("errors.workVault", &[("error", e)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_is_saved_replaced_and_forgotten() {
        let target = format!("tinyworld-test-{}/login", std::process::id());
        let of = |token: &str| Login {
            user: "https://tracker.example".into(),
            token: token.into(),
        };
        assert!(login(&target).unwrap().is_none());
        for token in ["first", "thứ hai"] {
            save_login(&target, &of(token)).unwrap();
            assert!(login(&target).unwrap() == Some(of(token)));
        }
        forget_login(&target).unwrap();
        assert!(login(&target).unwrap().is_none());
        forget_login(&target).unwrap();
    }

    #[test]
    fn locked_data_hides_the_text_and_opens_again() {
        let text = "tên khách và nội dung task".as_bytes();
        let locked = lock(text).unwrap();
        assert!(!locked.windows(5).any(|part| part == &text[..5]));
        assert_eq!(unlock(&locked).unwrap(), text);
        assert!(unlock(&lock(b"").unwrap()).unwrap().is_empty());
        assert!(unlock(b"not locked").is_err());
        let mut broken = locked;
        let last = broken.len() - 1;
        broken[last] ^= 1;
        assert!(unlock(&broken).is_err());
    }
}
