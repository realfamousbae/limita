use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_EXPAND_SZ, REG_SZ, RegCloseKey,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};

const BROADCAST_WAIT_MS: u32 = 2_000;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

struct Environment(HKEY);

impl Drop for Environment {
    fn drop(&mut self) {
        // SAFETY: the key was opened by `edit` and is closed only here.
        unsafe { RegCloseKey(self.0) };
    }
}

/// Lets `change` replace the user's PATH. Anything unexpected leaves it as it is.
pub fn edit(change: impl FnOnce(&str) -> Option<String>) -> Result<(), ()> {
    let mut key = null_mut();
    let access = KEY_QUERY_VALUE | KEY_SET_VALUE;
    // SAFETY: the name is NUL-terminated and `key` outlives the call.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide("Environment").as_ptr(),
            0,
            access,
            &mut key,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(());
    }

    let environment = Environment(key);
    let (path, kind) = environment.read()?;
    let Some(path) = change(&path) else {
        return Ok(());
    };
    environment.write(&path, kind)?;
    announce();
    Ok(())
}

impl Environment {
    fn read(&self) -> Result<(String, u32), ()> {
        let name = wide("Path");
        let mut kind = 0;
        let mut bytes = 0;
        // SAFETY: a null buffer only asks for the size and type.
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                name.as_ptr(),
                null(),
                &mut kind,
                null_mut(),
                &mut bytes,
            )
        };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok((String::new(), REG_EXPAND_SZ));
        }
        if status != ERROR_SUCCESS || !matches!(kind, REG_SZ | REG_EXPAND_SZ) {
            return Err(());
        }

        let mut text = vec![0u16; (bytes as usize).div_ceil(size_of::<u16>())];
        // SAFETY: `text` holds at least `bytes` bytes. A value that grew meanwhile fails.
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                name.as_ptr(),
                null(),
                &mut kind,
                text.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(());
        }
        text.truncate(bytes as usize / size_of::<u16>());
        while text.last() == Some(&0) {
            text.pop();
        }
        Ok((String::from_utf16(&text).map_err(|_| ())?, kind))
    }

    fn write(&self, path: &str, kind: u32) -> Result<(), ()> {
        let text = wide(path);
        let bytes = u32::try_from(size_of_val(text.as_slice())).map_err(|_| ())?;
        // SAFETY: `text` is NUL-terminated and `bytes` long.
        let status = unsafe {
            RegSetValueExW(
                self.0,
                wide("Path").as_ptr(),
                0,
                kind,
                text.as_ptr().cast(),
                bytes,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(());
        }
        Ok(())
    }
}

/// New terminal windows then see the change without signing out.
fn announce() {
    let area = wide("Environment");
    // SAFETY: the string outlives this synchronous call.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            area.as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            BROADCAST_WAIT_MS,
            null_mut(),
        );
    }
}
