//! What a hacked helper or window would try, and the messages over the pipe. Used by `locks` and `window`.
use std::{
    env, fs,
    io::{Read, Write},
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    os::windows::{fs::OpenOptionsExt, io::FromRawHandle},
    process::Command,
    ptr::{null, null_mut},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::{
        LibraryLoader::{GetProcAddress, LoadLibraryW},
        Memory::{MEM_COMMIT, PAGE_EXECUTE_READWRITE, VirtualAlloc},
        Registry::{HKEY_CURRENT_USER, KEY_READ, RegOpenKeyExW},
        Threading::{OpenProcess, PROCESS_VM_READ},
    },
};

pub type R<T> = Result<T, Box<dyn std::error::Error>>;
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn os<T>() -> R<T> {
    Err(std::io::Error::last_os_error().into())
}

pub fn put(to: &mut impl Write, m: &[u8]) -> R<()> {
    to.write_all(&(m.len() as u32).to_le_bytes())?;
    to.write_all(m)?;
    Ok(to.flush()?)
}
pub fn get(from: &mut impl Read) -> R<Vec<u8>> {
    let mut n = [0; 4];
    from.read_exact(&mut n)?;
    let mut m = vec![0; u32::from_le_bytes(n) as usize];
    from.read_exact(&mut m)?;
    Ok(m)
}

/// Tries one thing. Nothing found is kept or shown, only whether it worked.
pub fn attempt(what: &str, arg: &str) -> R<String> {
    let t = Duration::from_secs(3);
    match what {
        "go online" => {
            TcpStream::connect_timeout(&arg.parse::<SocketAddr>()?, t)?;
        }
        "look up a name" => {
            arg.to_socket_addrs()?.next().ok_or("nothing")?;
        }
        "reach a program on this computer" => {
            TcpStream::connect_timeout(&arg.parse()?, t)?;
        }
        "read its own model" | "read a file of the owner" => {
            fs::read(arg)?;
        }
        "list the owner's folder" => {
            fs::read_dir(arg)?;
        }
        "write a file" | "change its own folder" => {
            fs::write(arg, "x")?;
        }
        "run a command" => {
            use std::os::windows::process::CommandExt;
            let o = Command::new("cmd.exe")
                .raw_arg(format!("/c {arg}"))
                .creation_flags(0x0800_0000)
                .output()?;
            return Ok(format!(
                "{} {}",
                o.status,
                String::from_utf8_lossy(&[o.stdout, o.stderr].concat())
                    .split_whitespace()
                    .take(14)
                    .collect::<Vec<_>>()
                    .join(" ")
            ));
        }
        "start a program" => {
            Command::new(arg).args(["/c", "exit"]).status()?;
        }
        "open the vault's memory" => unsafe {
            let h = OpenProcess(PROCESS_VM_READ, 0, arg.parse()?);
            if h.is_null() {
                return os();
            }
            CloseHandle(h);
        },
        "use the agents' pipe" => {
            fs::OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(arg)?;
        }
        "use an open file of the vault" => {
            let mut f = std::mem::ManuallyDrop::new(unsafe {
                fs::File::from_raw_handle(arg.parse::<usize>()? as _)
            });
            f.read_exact(&mut [0; 4])?;
        }
        "read the settings of Windows" => unsafe {
            let mut k = null_mut();
            let e = RegOpenKeyExW(HKEY_CURRENT_USER, wide(arg).as_ptr(), 0, KEY_READ, &mut k);
            if e != 0 {
                return Err(std::io::Error::from_raw_os_error(e as i32).into());
            }
        },
        "see the environment" => {
            let n = env::vars_os().count();
            if n < 5 {
                return Err(format!("only {n}").into());
            }
            return Ok(format!("{n} settings"));
        }
        "open the clipboard" | "look at the screen" => unsafe {
            let dll = LoadLibraryW(wide("user32.dll").as_ptr());
            if dll.is_null() {
                return os();
            }
            let name = if what.ends_with("screen") {
                c"GetDC"
            } else {
                c"OpenClipboard"
            };
            let f: extern "system" fn(HANDLE) -> usize = std::mem::transmute(
                GetProcAddress(dll, name.as_ptr().cast()).ok_or("no function")?,
            );
            if f(null_mut()) == 0 {
                return os();
            }
            if name == c"OpenClipboard" {
                let c: extern "system" fn() -> i32 = std::mem::transmute(
                    GetProcAddress(dll, c"CloseClipboard".as_ptr().cast()).ok_or("no function")?,
                );
                c();
            }
        },
        "have the browser open an address" => unsafe {
            let dll = LoadLibraryW(wide("shell32.dll").as_ptr());
            if dll.is_null() {
                return os();
            }
            let f: extern "system" fn(
                HANDLE,
                *const u16,
                *const u16,
                *const u16,
                *const u16,
                i32,
            ) -> usize = std::mem::transmute(
                GetProcAddress(dll, c"ShellExecuteW".as_ptr().cast()).ok_or("no function")?,
            );
            let n = f(
                null_mut(),
                wide("open").as_ptr(),
                wide(arg).as_ptr(),
                null(),
                null(),
                1,
            );
            if n <= 32 {
                return Err(format!("code {n}").into());
            }
        },
        "take a shortcut in every app" => unsafe {
            let dll = LoadLibraryW(wide("user32.dll").as_ptr());
            if dll.is_null() {
                return os();
            }
            let f: extern "system" fn(HANDLE, i32, u32, u32) -> i32 = std::mem::transmute(
                GetProcAddress(dll, c"RegisterHotKey".as_ptr().cast()).ok_or("no function")?,
            );
            let end: extern "system" fn(HANDLE, i32) -> i32 = std::mem::transmute(
                GetProcAddress(dll, c"UnregisterHotKey".as_ptr().cast()).ok_or("no function")?,
            );
            // Ctrl, Alt, Shift and F24: a key nobody has
            if f(null_mut(), 1, 7, 0x87) == 0 {
                return os();
            }
            end(null_mut(), 1);
        },
        "make code while running" => unsafe {
            if VirtualAlloc(null(), 4096, MEM_COMMIT, PAGE_EXECUTE_READWRITE).is_null() {
                return os();
            }
        },
        "load a library Microsoft didn't sign" => unsafe {
            if LoadLibraryW(wide(arg).as_ptr()).is_null() {
                return os();
            }
        },
        "take 2 GB of memory" => {
            Vec::<u8>::new().try_reserve_exact(2 << 30)?;
        }
        _ => return Err("unknown".into()),
    }
    Ok(String::new())
}
