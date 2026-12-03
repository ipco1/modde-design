//! Per-user ownership of the Windows `fc:` scheme. Only this Settings button writes to the registry.

use crate::app::FrankApp;
use crate::settings::rows;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{Id, Ui};
use std::io;
use std::ptr::{null, null_mut};

type KeyHandle = isize;
const CLASSES_ROOT: KeyHandle = 0x8000_0000u32 as i32 as KeyHandle;
const CURRENT_USER: KeyHandle = 0x8000_0001u32 as i32 as KeyHandle;
const KEY_QUERY_VALUE: u32 = 1;
const KEY_WRITE: u32 = 0x0002_0006;
const NOT_FOUND: i32 = 2;
const NEW_KEY: u32 = 1;
const REG_SZ: u32 = 1;
const PATH: &str = r"Software\Classes\fc";
const OWNER_VALUE: &str = "Modde handler owner";
const OWNER: &str = "modde.design";

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegOpenKeyExW(key: KeyHandle, subkey: *const u16, options: u32, access: u32, result: *mut KeyHandle) -> i32;
    fn RegCreateKeyExW(
        key: KeyHandle, subkey: *const u16, reserved: u32, class: *const u16, options: u32,
        access: u32, security: *const std::ffi::c_void, result: *mut KeyHandle, disposition: *mut u32,
    ) -> i32;
    fn RegCloseKey(key: KeyHandle) -> i32;
    fn RegQueryValueExW(
        key: KeyHandle, name: *const u16, reserved: *mut u32, kind: *mut u32, value: *mut u8, size: *mut u32,
    ) -> i32;
    fn RegSetValueExW(key: KeyHandle, name: *const u16, reserved: u32, kind: u32, value: *const u8, size: u32) -> i32;
    fn RegDeleteTreeW(key: KeyHandle, subkey: *const u16) -> i32;
}

struct Key(KeyHandle);

impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Registration {
    NotRegistered,
    Modde,
    AnotherApp,
}

pub(super) fn show(app: &mut FrankApp, ui: &mut Ui) {
    let id = Id::unique("modde-link-handler-status");
    let status = ui.data_mut(|data| data.get_temp_mut_or_insert_with(id, || registration().map_err(|e| e.to_string())).clone());
    let label = match &status {
        Ok(Registration::NotRegistered) => "Enable",
        Ok(Registration::Modde) => "Disable",
        Ok(Registration::AnotherApp) => "In use",
        Err(_) => "Unavailable",
    };
    let description = match &status {
        Ok(Registration::AnotherApp) => "Another app already handles this link type.",
        Err(error) => error,
        _ => "Open board and item links from other apps on this device.",
    };
    let enabled = matches!(status, Ok(Registration::NotRegistered | Registration::Modde));
    rows::row(ui, "Open Modde links", description, |ui| {
        let response = ui.add_enabled_ui(enabled, |ui| widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, label));
        if response.inner.clicked() {
            let result = if status == Ok(Registration::Modde) { disable() } else { enable() };
            app.status = match result {
                Ok(()) => format!("Modde links {}", if label == "Enable" { "enabled" } else { "disabled" }),
                Err(error) => format!("Could not change link registration: {error}"),
            };
            ui.data_mut(|data| data.remove::<Result<Registration, String>>(id));
        }
    });
}

fn registration() -> io::Result<Registration> {
    if let Some(key) = open(CURRENT_USER, PATH)?
        && has_owner(&key)?
    {
        return Ok(Registration::Modde);
    }
    Ok(if open(CLASSES_ROOT, "fc")?.is_some() { Registration::AnotherApp } else { Registration::NotRegistered })
}

fn enable() -> io::Result<()> {
    if registration()? != Registration::NotRegistered {
        return Err(io::Error::other("The fc link type already has a registration"));
    }
    let executable = std::env::current_exe()?;
    let executable = executable.to_str().ok_or_else(|| io::Error::other("The executable path is not Unicode"))?;
    let (key, created) = create(CURRENT_USER, PATH)?;
    if !created {
        return Err(io::Error::other("The fc link type already has a registration"));
    }
    let result = (|| {
        set(&key, OWNER_VALUE, OWNER)?;
        set(&key, "", "URL:Modde Link")?;
        let (command, _) = create(key.0, r"shell\open\command")?;
        set(&command, "", &activation_command(executable))?;
        set(&key, "URL Protocol", "")
    })();
    drop(key);
    if let Err(error) = result {
        delete().map_err(|rollback| io::Error::other(format!("{error}; could not undo setup: {rollback}")))?;
        return Err(error);
    }
    Ok(())
}

fn activation_command(executable: &str) -> String {
    format!("\"{executable}\" --activate-link \"%1\"")
}

fn disable() -> io::Result<()> {
    if registration()? != Registration::Modde {
        return Err(io::Error::other("Modde does not own the fc link registration"));
    }
    delete()
}

fn open(root: KeyHandle, path: &str) -> io::Result<Option<Key>> {
    let mut key = 0;
    let status = unsafe { RegOpenKeyExW(root, wide(path).as_ptr(), 0, KEY_QUERY_VALUE, &mut key) };
    if status == NOT_FOUND { return Ok(None) }
    check(status)?;
    Ok(Some(Key(key)))
}

fn create(root: KeyHandle, path: &str) -> io::Result<(Key, bool)> {
    let mut key = 0;
    let mut disposition = 0;
    let status = unsafe {
        RegCreateKeyExW(root, wide(path).as_ptr(), 0, null(), 0, KEY_WRITE, null(), &mut key, &mut disposition)
    };
    check(status)?;
    Ok((Key(key), disposition == NEW_KEY))
}

fn has_owner(key: &Key) -> io::Result<bool> {
    let owner = wide(OWNER);
    let mut value = [0u16; 32];
    let mut size = (value.len() * 2) as u32;
    let mut kind = 0;
    let status = unsafe {
        RegQueryValueExW(key.0, wide(OWNER_VALUE).as_ptr(), null_mut(), &mut kind, value.as_mut_ptr().cast(), &mut size)
    };
    if status == NOT_FOUND { return Ok(false) }
    check(status)?;
    Ok(kind == REG_SZ && size as usize == owner.len() * 2 && value.starts_with(&owner))
}

fn set(key: &Key, name: &str, value: &str) -> io::Result<()> {
    let value = wide(value);
    let status = unsafe {
        RegSetValueExW(key.0, wide(name).as_ptr(), 0, REG_SZ, value.as_ptr().cast(), (value.len() * 2) as u32)
    };
    check(status)
}

fn delete() -> io::Result<()> {
    check(unsafe { RegDeleteTreeW(CURRENT_USER, wide(PATH).as_ptr()) })
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn check(status: i32) -> io::Result<()> {
    if status == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(status)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registered_command_quotes_the_executable_and_delivers_one_activation_argument() {
        let command = activation_command(r"C:\Program Files\Modde\frankencanvas.exe");
        assert_eq!(command, r#""C:\Program Files\Modde\frankencanvas.exe" --activate-link "%1""#);
    }
}
