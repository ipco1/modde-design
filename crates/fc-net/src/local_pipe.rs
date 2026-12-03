//! Same-user local named pipes for the Windows live bridge. No socket or network listener is opened.

mod security;

use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, RawHandle};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const PIPE_ACCESS_DUPLEX: u32 = 3;
const FILE_FLAG_FIRST_PIPE_INSTANCE: u32 = 0x0008_0000;
const PIPE_NOWAIT: u32 = 1;
const PIPE_REJECT_REMOTE_CLIENTS: u32 = 8;
const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
const ERROR_NO_DATA: i32 = 232;
const ERROR_PIPE_NOT_CONNECTED: i32 = 233;
const ERROR_PIPE_CONNECTED: i32 = 535;
const ERROR_PIPE_LISTENING: i32 = 536;
const BUFFER_BYTES: u32 = 64 * 1024;
// ponytail: fixed connection budget (512 KiB pipe buffers), with bounded waits instead of overlapped I/O.
pub const INSTANCES: u32 = 4;
pub const ACCEPT_POLL: Duration = Duration::from_millis(50);
const IO_POLL: Duration = Duration::from_millis(5);

#[repr(C)]
struct SecurityAttributes {
    length: u32,
    descriptor: *mut c_void,
    inherit: i32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateNamedPipeW(
        name: *const u16, access: u32, mode: u32, instances: u32, output: u32, input: u32, timeout: u32,
        security: *const SecurityAttributes,
    ) -> RawHandle;
    fn ConnectNamedPipe(pipe: RawHandle, overlapped: *mut c_void) -> i32;
    fn DisconnectNamedPipe(pipe: RawHandle) -> i32;
    fn SetNamedPipeHandleState(pipe: RawHandle, mode: *const u32, count: *mut u32, timeout: *mut u32) -> i32;
    fn PeekNamedPipe(
        pipe: RawHandle, buffer: *mut c_void, size: u32, read: *mut u32, available: *mut u32, remaining: *mut u32,
    ) -> i32;
}

/// A pipe instance. The caller must let only one worker accept from this instance.
pub struct Listener(File);

/// The pipe namespace includes the authenticated Windows account and the caller's opaque local project key.
pub struct Address {
    name: String,
    user: String,
}

impl Address {
    pub fn new(key: &str) -> io::Result<Self> {
        if key.is_empty() || key.len() > 64 || !key.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Invalid local pipe key"));
        }
        let user = security::user_sid()?;
        let name = format!(r"\\.\pipe\modde-live-{user}-{key}");
        Ok(Self { name, user })
    }

    pub fn listen(&self, first: bool) -> io::Result<Listener> {
        let name = security::wide(&self.name);
        let descriptor = security::descriptor(&self.user)?;
        let security = SecurityAttributes {
            length: size_of::<SecurityAttributes>() as u32,
            descriptor: descriptor.0,
            inherit: 0,
        };
        let mut access = PIPE_ACCESS_DUPLEX;
        if first {
            access |= FILE_FLAG_FIRST_PIPE_INSTANCE;
        }
        // SAFETY: name is null-terminated and the descriptor and attributes live through creation.
        let raw = unsafe {
            CreateNamedPipeW(
                name.as_ptr(), access, PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS, INSTANCES, BUFFER_BYTES,
                BUFFER_BYTES, 0, &security,
            )
        };
        if raw as isize == -1 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: CreateNamedPipeW succeeded and transferred a new handle.
        Ok(Listener(unsafe { File::from_raw_handle(raw) }))
    }

    pub fn connect(&self, timeout: Duration) -> io::Result<Client> {
        // Identification-only prevents a server from using the client's identity before we verify its owner.
        let file = OpenOptions::new().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION).open(&self.name)?;
        let raw = file.as_raw_handle();
        security::require_owner(raw, &self.user)?;
        // SAFETY: raw is a live pipe; only the blocking mode is changed.
        if unsafe { SetNamedPipeHandleState(raw, &PIPE_NOWAIT, null_mut(), null_mut()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Client { file, deadline: Instant::now() + timeout })
    }
}

impl Listener {
    pub fn try_accept<'a>(&'a mut self, timeout: Duration, stop: &'a AtomicBool) -> io::Result<Option<Connection<'a>>> {
        // SAFETY: The listener owns a live, non-overlapped pipe instance.
        if unsafe { ConnectNamedPipe(self.0.as_raw_handle(), null_mut()) } != 0 {
            // In PIPE_NOWAIT this means the instance is ready to listen, not that a client connected.
            return Ok(None);
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(ERROR_PIPE_LISTENING) => return Ok(None),
            Some(ERROR_NO_DATA) => {
                self.disconnect()?;
                return Ok(None);
            }
            Some(ERROR_PIPE_CONNECTED) => {}
            _ => return Err(error),
        }
        Ok(Some(Connection { listener: self, stop, deadline: Instant::now() + timeout }))
    }

    fn disconnect(&self) -> io::Result<()> {
        // SAFETY: This instance remains open, exclusively owned by the listener.
        if unsafe { DisconnectNamedPipe(self.0.as_raw_handle()) } == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_PIPE_NOT_CONNECTED) {
                return Err(error);
            }
        }
        Ok(())
    }
}

pub struct Client {
    file: File,
    deadline: Instant,
}

pub struct Connection<'a> {
    listener: &'a mut Listener,
    stop: &'a AtomicBool,
    deadline: Instant,
}

impl Connection<'_> {
    /// Begin accepting the next client; the caller must keep the connection until the peer has read its reply.
    pub fn finish(self) -> io::Result<()> {
        self.listener.disconnect()
    }
}

impl Read for Client {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        retry(self.deadline, None, || read(&mut self.file, bytes))
    }
}

impl Write for Client {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        retry(self.deadline, None, || write(&mut self.file, bytes))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for Connection<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        retry(self.deadline, Some(self.stop), || read(&mut self.listener.0, bytes))
    }
}

impl Write for Connection<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        retry(self.deadline, Some(self.stop), || write(&mut self.listener.0, bytes))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn read(file: &mut File, bytes: &mut [u8]) -> io::Result<usize> {
    if bytes.is_empty() {
        return Ok(0);
    }
    let mut available = 0;
    // With no queued data, File::read can report EOF on a nonblocking pipe. Check the pipe first.
    // SAFETY: this worker owns the live pipe handle, and available is a writable byte count.
    if unsafe { PeekNamedPipe(file.as_raw_handle(), null_mut(), 0, null_mut(), &mut available, null_mut()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if available == 0 {
        return Err(io::ErrorKind::WouldBlock.into());
    }
    let len = bytes.len().min(available as usize);
    file.read(&mut bytes[..len])
}

fn write(file: &mut File, bytes: &[u8]) -> io::Result<usize> {
    match file.write(bytes)? {
        0 if !bytes.is_empty() => Err(io::ErrorKind::WouldBlock.into()),
        written => Ok(written),
    }
}

fn retry<T>(deadline: Instant, stop: Option<&AtomicBool>, mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    loop {
        if stop.is_some_and(|stop| stop.load(Ordering::Acquire)) {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "The app is closing"));
        }
        if Instant::now() >= deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        match attempt() {
            Err(error) if error.raw_os_error() == Some(ERROR_NO_DATA) || error.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(IO_POLL);
            }
            result => return result,
        }
    }
}
