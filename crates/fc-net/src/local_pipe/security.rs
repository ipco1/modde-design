//! Win32 security descriptor and identity checks for the local live pipe.

use std::ffi::c_void;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::ptr::null_mut;

const TOKEN_QUERY: u32 = 0x0008;
const TOKEN_USER: u32 = 1;
const OWNER_SECURITY_INFORMATION: u32 = 1;
const SE_FILE_OBJECT: u32 = 1;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> RawHandle;
    fn LocalFree(memory: *mut c_void) -> *mut c_void;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenProcessToken(process: RawHandle, access: u32, token: *mut RawHandle) -> i32;
    fn GetTokenInformation(token: RawHandle, class: u32, out: *mut c_void, size: u32, used: *mut u32) -> i32;
    fn ConvertSidToStringSidW(sid: *mut c_void, out: *mut *mut u16) -> i32;
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        text: *const u16, revision: u32, out: *mut *mut c_void, size: *mut u32,
    ) -> i32;
    fn GetSecurityInfo(
        handle: RawHandle, kind: u32, info: u32, owner: *mut *mut c_void, group: *mut *mut c_void,
        dacl: *mut *mut c_void, sacl: *mut *mut c_void, descriptor: *mut *mut c_void,
    ) -> u32;
}

pub(super) struct LocalAllocation(pub(super) *mut c_void);

impl Drop for LocalAllocation {
    fn drop(&mut self) {
        // SAFETY: Windows allocated this pointer with LocalAlloc and ownership is unique.
        unsafe { LocalFree(self.0) };
    }
}

pub(super) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub(super) fn user_sid() -> io::Result<String> {
    let mut handle = null_mut();
    // SAFETY: GetCurrentProcess returns a process pseudo-handle; handle is a writable out parameter.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut handle) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: OpenProcessToken returned a live handle owned by this function.
    let token = unsafe { OwnedHandle::from_raw_handle(handle) };
    let mut used = 0;
    // SAFETY: A null buffer of size zero requests the required buffer size.
    unsafe { GetTokenInformation(token.as_raw_handle(), TOKEN_USER, null_mut(), 0, &mut used) };
    if used == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut info = vec![0usize; (used as usize).div_ceil(size_of::<usize>())];
    // SAFETY: The buffer has at least used bytes, aligned for the TOKEN_USER pointer at its start.
    if unsafe { GetTokenInformation(token.as_raw_handle(), TOKEN_USER, info.as_mut_ptr().cast(), used, &mut used) }
        == 0
    {
        return Err(io::Error::last_os_error());
    }
    sid_string(info[0] as *mut c_void)
}

pub(super) fn descriptor(sid: &str) -> io::Result<LocalAllocation> {
    let text = wide(&format!("O:{sid}D:P(A;;GA;;;{sid})"));
    let mut descriptor = null_mut();
    // SAFETY: text is null-terminated and the out parameter is writable.
    if unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(text.as_ptr(), 1, &mut descriptor, null_mut()) }
        == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(LocalAllocation(descriptor))
}

pub(super) fn require_owner(handle: RawHandle, user: &str) -> io::Result<()> {
    let mut owner = null_mut();
    let mut descriptor = null_mut();
    // SAFETY: The caller owns a valid pipe handle. Only owner and descriptor are requested.
    let error = unsafe {
        GetSecurityInfo(
            handle, SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION, &mut owner, null_mut(),
            null_mut(), null_mut(), &mut descriptor,
        )
    };
    if error != 0 {
        return Err(io::Error::from_raw_os_error(error as i32));
    }
    let _descriptor = LocalAllocation(descriptor);
    if sid_string(owner)? != user {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "The live pipe belongs to another Windows user"));
    }
    Ok(())
}

fn sid_string(sid: *mut c_void) -> io::Result<String> {
    let mut text = null_mut();
    // SAFETY: Callers pass a SID in a valid security buffer that stays live through the call.
    if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let _allocation = LocalAllocation(text.cast());
    let mut len = 0;
    // SAFETY: ConvertSidToStringSidW returned a null-terminated UTF-16 allocation.
    unsafe {
        while *text.add(len) != 0 {
            len += 1;
        }
        String::from_utf16(std::slice::from_raw_parts(text, len)).map_err(io::Error::other)
    }
}
