use std::{env, io, os::windows::ffi::OsStrExt, path::Path, ptr::null_mut};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::*,
    },
    core::{PCWSTR, w},
};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("LocalMediaService");

fn command(exe: &Path) -> Vec<u16> {
    std::iter::once(b'"' as u16)
        .chain(exe.as_os_str().encode_wide())
        .chain("\" --start-tray\0".encode_utf16())
        .collect()
}

fn registered() -> io::Result<Option<Vec<u16>>> {
    let mut value = [0u16; 261];
    let mut bytes = size_of_val(&value) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ | RRF_NOEXPAND,
            null_mut(),
            value.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    match status {
        ERROR_FILE_NOT_FOUND => Ok(None),
        ERROR_SUCCESS => Ok(Some(value[..bytes as usize / 2].to_vec())),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

pub fn enabled() -> io::Result<bool> {
    Ok(registered()? == Some(command(&env::current_exe()?)))
}

pub fn set(enable: bool) -> io::Result<()> {
    let value = command(&env::current_exe()?);
    if value.len() > 261 {
        return Err(io::Error::other(
            "Слишком длинный путь для автозапуска Windows.",
        ));
    }
    let previous = registered()?;
    if let Some(other) = &previous
        && *other != value
    {
        if !enable || !String::from_utf16_lossy(other).ends_with("\" --start-tray\0") {
            return Err(io::Error::other(
                "Запись автозапуска занята другой программой.",
            ));
        }
        // A portable installation was moved. Only an explicit opt-in replaces it.
    }
    let status = unsafe {
        if enable {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                NAME,
                REG_SZ,
                value.as_ptr().cast(),
                std::mem::size_of_val(value.as_slice()) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME)
        }
    };
    match status {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND if !enable => Ok(()),
        ERROR_SUCCESS => Ok(()),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

#[test]
fn quoted_startup_path() {
    let path = Path::new(r"C:\Мои программы\LocalMediaService.exe");
    assert_eq!(
        String::from_utf16(&command(path)).unwrap(),
        "\"C:\\Мои программы\\LocalMediaService.exe\" --start-tray\0"
    );
}
