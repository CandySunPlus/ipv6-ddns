//! One local credential, scoped to the interactive user. No command-line secrets.
#[cfg(windows)]
mod native {
    use std::ptr::null_mut;
    use windows_sys::Win32::{
        Foundation::{ERROR_NOT_FOUND, GetLastError},
        Security::Credentials::*,
    };
    fn target() -> Vec<u16> {
        "IPv6DDNS/desktop-resume/v1\0".encode_utf16().collect()
    }
    pub fn read() -> Result<Option<Vec<u8>>, ()> {
        let mut item = null_mut();
        unsafe {
            if CredReadW(target().as_ptr(), CRED_TYPE_GENERIC, 0, &mut item) == 0 {
                return if GetLastError() == ERROR_NOT_FOUND {
                    Ok(None)
                } else {
                    Err(())
                };
            }
            let bytes = if (*item).CredentialBlobSize == 0 {
                vec![]
            } else {
                std::slice::from_raw_parts(
                    (*item).CredentialBlob,
                    (*item).CredentialBlobSize as usize,
                )
                .to_vec()
            };
            CredFree(item.cast());
            Ok(Some(bytes))
        }
    }
    pub fn add(data: &mut [u8]) -> Result<(), ()> {
        if data.len() > 2560 || read()?.is_some() {
            return Err(());
        }
        let mut target = target();
        let item = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            CredentialBlob: data.as_mut_ptr(),
            CredentialBlobSize: data.len() as u32,
            ..Default::default()
        };
        (unsafe { CredWriteW(&item, 0) } != 0)
            .then_some(())
            .ok_or(())
    }
    pub fn remove() -> Result<(), ()> {
        unsafe {
            (CredDeleteW(target().as_ptr(), CRED_TYPE_GENERIC, 0) != 0
                || GetLastError() == ERROR_NOT_FOUND)
                .then_some(())
                .ok_or(())
        }
    }
}

#[cfg(target_os = "macos")]
mod native {
    use std::{ffi::c_void, ptr::null_mut};
    type Item = *mut c_void;
    const SERVICE: &[u8] = b"com.ipv6ddns.app.desktop-resume.v1";
    const ACCOUNT: &[u8] = b"local-session";
    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        fn SecKeychainFindGenericPassword(
            k: Item,
            n: u32,
            s: *const u8,
            m: u32,
            a: *const u8,
            len: *mut u32,
            out: *mut Item,
            item: *mut Item,
        ) -> i32;
        fn SecKeychainAddGenericPassword(
            k: Item,
            n: u32,
            s: *const u8,
            m: u32,
            a: *const u8,
            len: u32,
            data: *const u8,
            item: *mut Item,
        ) -> i32;
        fn SecKeychainItemFreeContent(attrs: Item, data: Item) -> i32;
        fn SecKeychainItemDelete(item: Item) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(item: Item);
    }
    fn find(len: *mut u32, out: *mut Item, item: *mut Item) -> Result<bool, ()> {
        match unsafe {
            SecKeychainFindGenericPassword(
                null_mut(),
                SERVICE.len() as _,
                SERVICE.as_ptr(),
                ACCOUNT.len() as _,
                ACCOUNT.as_ptr(),
                len,
                out,
                item,
            )
        } {
            0 => Ok(true),
            -25300 => Ok(false),
            _ => Err(()),
        }
    }
    pub fn read() -> Result<Option<Vec<u8>>, ()> {
        let mut n = 0;
        let mut data = null_mut();
        if !find(&mut n, &mut data, null_mut())? {
            return Ok(None);
        }
        unsafe {
            let bytes = if n == 0 {
                vec![]
            } else {
                std::slice::from_raw_parts(data.cast::<u8>(), n as usize).to_vec()
            };
            SecKeychainItemFreeContent(null_mut(), data);
            Ok(Some(bytes))
        }
    }
    pub fn add(data: &mut [u8]) -> Result<(), ()> {
        (unsafe {
            SecKeychainAddGenericPassword(
                null_mut(),
                SERVICE.len() as _,
                SERVICE.as_ptr(),
                ACCOUNT.len() as _,
                ACCOUNT.as_ptr(),
                data.len() as _,
                data.as_ptr(),
                null_mut(),
            )
        } == 0)
            .then_some(())
            .ok_or(())
    }
    pub fn remove() -> Result<(), ()> {
        let mut item = null_mut();
        if !find(null_mut(), null_mut(), &mut item)? {
            return Ok(());
        }
        unsafe {
            let status = SecKeychainItemDelete(item);
            CFRelease(item);
            (status == 0).then_some(()).ok_or(())
        }
    }
}
pub use native::{add, read, remove};
