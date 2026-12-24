//! Hands a link to the window that is already open, over a named pipe. By default
//! Windows lets only the same user write to it, and web pages cannot reach pipes.

use std::{
    fs::{File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Write},
    os::windows::io::FromRawHandle,
    path::Path,
    thread,
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::PIPE_ACCESS_DUPLEX,
        System::Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES,
        },
    },
    core::HSTRING,
};

const MAX_LINK: u64 = 64 * 1024;

/// One pipe per data folder, so test profiles stay apart.
fn name(data: &Path) -> String {
    format!(r"\\.\pipe\hellbender-{}", data.display().to_string().replace(['\\', '/', ':'], "-"))
}

/// Returns whether a running window took the link.
pub fn send(data: &Path, link: &str) -> bool {
    let attempt = || -> io::Result<()> {
        let mut pipe = OpenOptions::new().read(true).write(true).open(name(data))?;
        pipe.write_all(format!("{link}\n").as_bytes())?;
        pipe.read_exact(&mut [0]) // the receipt
    };
    for _ in 0..40 {
        match attempt() {
            Ok(()) => return true,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return false,
            Err(_) => thread::sleep(Duration::from_millis(50)), // busy with another link
        }
    }
    false
}

/// Calls `open` with every link other processes send.
pub fn receive(data: &Path, open: impl Fn(String) + Send + 'static) -> io::Result<()> {
    let name = HSTRING::from(name(data));
    let mut next = create(&name)?;
    thread::spawn(move || {
        loop {
            // SAFETY: the handle is open. An error means that the client was faster
            // or has left again; reading below tells which.
            let _ = unsafe {
                ConnectNamedPipe(HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&next)), None)
            };
            // The next end exists before this one closes, or a link in between finds no pipe.
            let Ok(fresh) = create(&name) else { return };
            let mut pipe = std::mem::replace(&mut next, fresh);
            let mut link = String::new();
            let read = BufReader::new((&pipe).take(MAX_LINK)).read_line(&mut link);
            if read.is_ok() && link.ends_with('\n') && pipe.write_all(&[1]).is_ok() {
                let _ = pipe.sync_all(); // waits for the client to read; it may be gone, which is fine
                open(link);
            }
        }
    });
    Ok(())
}

fn create(name: &HSTRING) -> io::Result<File> {
    // SAFETY: the name is null-terminated; the new handle is owned by the `File` alone.
    unsafe {
        let flags = PIPE_REJECT_REMOTE_CLIENTS; // the other defaults: bytes, blocking
        let pipe =
            CreateNamedPipeW(name, PIPE_ACCESS_DUPLEX, flags, PIPE_UNLIMITED_INSTANCES, 4096, 4096, 0, None);
        if pipe.is_invalid() { Err(io::Error::last_os_error()) } else { Ok(File::from_raw_handle(pipe.0)) }
    }
}
