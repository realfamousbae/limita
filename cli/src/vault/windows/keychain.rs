use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
use windows_sys::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};
use zeroize::Zeroize;

use crate::vault::{KEY_BYTES, Key};

fn target(service: &str, account: &str) -> Vec<u16> {
    format!("{service}/{account}")
        .encode_utf16()
        .chain([0])
        .collect()
}

pub fn read(service: &str, account: &str) -> Result<Option<Key>, ()> {
    let name = target(service, account);
    let mut entry = null_mut();

    // SAFETY: name is NUL-terminated. Credential Manager allocates the record
    // and its binary blob together. We copy the blob before freeing the record.
    unsafe {
        if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut entry) == 0 {
            if GetLastError() == ERROR_NOT_FOUND {
                return Ok(None);
            }
            return Err(());
        }

        let record = entry.as_ref().ok_or(())?;
        let result = copy_key(record);
        CredFree(entry.cast());
        result.map(Some)
    }
}

unsafe fn copy_key(record: &CREDENTIALW) -> Result<Key, ()> {
    if record.Persist != CRED_PERSIST_LOCAL_MACHINE {
        return Err(());
    }
    if record.CredentialBlobSize as usize != KEY_BYTES || record.CredentialBlob.is_null() {
        return Err(());
    }

    // SAFETY: the caller holds the exclusive record returned by CredReadW
    // until this copy is complete, and the blob size was checked above.
    let blob = unsafe { std::slice::from_raw_parts_mut(record.CredentialBlob, KEY_BYTES) };
    let key = Key::new(blob.to_vec());
    blob.zeroize();
    Ok(key)
}

pub fn write(service: &str, account: &str, key: &[u8]) -> Result<(), ()> {
    let mut name = target(service, account);
    let entry = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: name.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        CredentialBlob: key.as_ptr().cast_mut(),
        CredentialBlobSize: key.len().try_into().map_err(|_| ())?,
        ..CREDENTIALW::default()
    };

    // SAFETY: CredWriteW only reads the target name and key during this call.
    if unsafe { CredWriteW(&entry, 0) } == 0 {
        return Err(());
    }
    Ok(())
}

pub fn delete(service: &str, account: &str) -> Result<(), ()> {
    let name = target(service, account);
    // SAFETY: the NUL-terminated target outlives the call.
    if unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } != 0 {
        return Ok(());
    }
    // SAFETY: GetLastError has no preconditions.
    if unsafe { GetLastError() } == ERROR_NOT_FOUND {
        return Ok(());
    }
    Err(())
}
