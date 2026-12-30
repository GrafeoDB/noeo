//! Proof: does Windows Hello keep a key for noeo, and give the same one back each time, also after a restart?
//! `hello check`: what this computer has. Asks nothing.
//! `hello make <folder>`: makes a key in Windows and locks a made-up secret with it. Asks for face, finger or PIN.
//! `hello open <folder>`: opens it again and compares. Has to ask each time.
//! `hello steal <folder>`: tries to open it without Windows asking anything. Has to fail, also right after `open`.
//! `hello remove`: takes the key out of Windows again.
use std::{
    env, fs,
    path::Path,
    process::Command,
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::{
    Win32::{Security::Cryptography::*, UI::WindowsAndMessaging::GetForegroundWindow},
    core::w,
};

type R<T> = Result<T, Box<dyn std::error::Error>>;
fn ok(what: &str, e: i32) -> R<()> {
    if e == 0 {
        Ok(())
    } else {
        Err(format!("{what}: {:08x} {}", e, std::io::Error::from_raw_os_error(e)).into())
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Windows wants the owner's id in the name of the key.
fn name() -> R<Vec<u16>> {
    let o = String::from_utf8(
        Command::new("whoami")
            .args(["/user", "/fo", "csv", "/nh"])
            .output()?
            .stdout,
    )?;
    let sid = o
        .trim()
        .rsplit(',')
        .next()
        .ok_or("no id")?
        .trim_matches('"')
        .to_owned();
    Ok(wide(&format!("{sid}//noeo.proof//key")))
}
fn provider(which: *const u16) -> R<NCRYPT_PROV_HANDLE> {
    let mut p = 0;
    ok("provider", unsafe {
        NCryptOpenStorageProvider(&mut p, which, 0)
    })?;
    Ok(p)
}
fn number(h: NCRYPT_HANDLE, what: *const u16) -> R<u32> {
    let (mut v, mut n) = (0u32, 0);
    ok("property", unsafe {
        NCryptGetProperty(h, what, (&raw mut v).cast(), 4, &mut n, 0)
    })?;
    Ok(v)
}
fn set(h: NCRYPT_HANDLE, what: *const u16, v: &[u8]) -> R<()> {
    ok("set", unsafe {
        NCryptSetProperty(h, what, v.as_ptr(), v.len() as u32, 0)
    })
}
fn say(h: NCRYPT_HANDLE, text: &str) -> R<()> {
    set(
        h,
        NCRYPT_USE_CONTEXT_PROPERTY,
        &wide(text)
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect::<Vec<_>>(),
    )?;
    set(
        h,
        NCRYPT_WINDOW_HANDLE_PROPERTY,
        &(unsafe { GetForegroundWindow() } as usize).to_le_bytes(),
    )
}
fn key() -> R<NCRYPT_KEY_HANDLE> {
    let mut k = 0;
    ok("find the key", unsafe {
        NCryptOpenKey(
            provider(MS_NGC_KEY_STORAGE_PROVIDER)?,
            &mut k,
            name()?.as_ptr(),
            0,
            0,
        )
    })?;
    Ok(k)
}

type Crypt = unsafe extern "system" fn(
    NCRYPT_KEY_HANDLE,
    *const u8,
    u32,
    *const core::ffi::c_void,
    *mut u8,
    u32,
    *mut u32,
    u32,
) -> i32;
fn crypt(f: Crypt, k: NCRYPT_KEY_HANDLE, from: &[u8]) -> R<Vec<u8>> {
    let pad = BCRYPT_OAEP_PADDING_INFO {
        pszAlgId: BCRYPT_SHA256_ALGORITHM,
        pbLabel: null_mut(),
        cbLabel: 0,
    };
    let (mut to, mut n) = (vec![0; 512], 0);
    let e = unsafe {
        f(
            k,
            from.as_ptr(),
            from.len() as u32,
            (&raw const pad).cast(),
            to.as_mut_ptr(),
            512,
            &mut n,
            NCRYPT_PAD_OAEP_FLAG,
        )
    };
    let (e, how) = if e == 0 {
        (0, "OAEP")
    } else {
        (
            unsafe {
                f(
                    k,
                    from.as_ptr(),
                    from.len() as u32,
                    null(),
                    to.as_mut_ptr(),
                    512,
                    &mut n,
                    NCRYPT_PAD_PKCS1_FLAG,
                )
            },
            "PKCS1",
        )
    };
    ok("lock or open", e)?;
    println!("  padding: {how}");
    to.truncate(n as usize);
    Ok(to)
}

fn main() -> R<()> {
    let (what, folder) = (
        env::args().nth(1).unwrap_or_default(),
        env::args().nth(2).unwrap_or_default(),
    );
    let t = Instant::now();
    match what.as_str() {
        "check" => {
            println!(
                "Windows Hello's own key store opens: {}",
                provider(MS_NGC_KEY_STORAGE_PROVIDER).is_ok()
            );
            println!(
                "a chip for keys (TPM): {:?}",
                provider(MS_PLATFORM_KEY_STORAGE_PROVIDER)
                    .and_then(|p| number(p, NCRYPT_IMPL_TYPE_PROPERTY))
                    .map(|t| t & NCRYPT_IMPL_HARDWARE_FLAG != 0)
            );
            println!("a key of this test already there: {}", key().is_ok());
        }
        "make" => {
            let mut k = 0;
            ok("make", unsafe {
                NCryptCreatePersistedKey(
                    provider(MS_NGC_KEY_STORAGE_PROVIDER)?,
                    &mut k,
                    BCRYPT_RSA_ALGORITHM,
                    name()?.as_ptr(),
                    0,
                    NCRYPT_OVERWRITE_KEY_FLAG,
                )
            })?;
            set(k, NCRYPT_LENGTH_PROPERTY, &2048u32.to_le_bytes())?;
            set(
                k,
                NCRYPT_KEY_USAGE_PROPERTY,
                &NCRYPT_ALLOW_DECRYPT_FLAG.to_le_bytes(),
            )?;
            // 1: never without asking
            if let Err(e) = set(k, w!("NgcCacheType"), &1u32.to_le_bytes()) {
                println!("  NgcCacheType: {e}");
                set(k, w!("NgcCacheTypeProperty"), &1u32.to_le_bytes())?;
            }
            say(k, "Test: make a key for noeo")?;
            ok("finish", unsafe { NCryptFinalizeKey(k, 0) })?;
            println!(
                "made in {} ms, kept by a chip: {:?}",
                t.elapsed().as_millis(),
                number(k, NCRYPT_IMPL_TYPE_PROPERTY).map(|t| t & NCRYPT_IMPL_HARDWARE_FLAG != 0)
            );
            let mut secret = [0u8; 32];
            ok("random", unsafe {
                BCryptGenRandom(
                    null_mut(),
                    secret.as_mut_ptr(),
                    32,
                    BCRYPT_USE_SYSTEM_PREFERRED_RNG,
                )
            })?;
            fs::create_dir_all(&folder)?;
            let locked = crypt(NCryptEncrypt, k, &secret)?;
            // A made-up secret, kept open next to the locked one only to compare
            fs::write(Path::new(&folder).join("locked"), locked)?;
            fs::write(Path::new(&folder).join("made-up"), secret)?;
        }
        "open" => {
            let k = key()?;
            say(k, "Test: open noeo")?;
            set(k, w!("PinCacheIsGestureRequired"), &1u32.to_le_bytes())?;
            let secret = crypt(
                NCryptDecrypt,
                k,
                &fs::read(Path::new(&folder).join("locked"))?,
            )?;
            println!(
                "opened in {} ms, the same secret: {}",
                t.elapsed().as_millis(),
                secret == fs::read(Path::new(&folder).join("made-up"))?
            );
        }
        // What a harmful program would do: ask without letting Windows show anything
        "steal" => {
            let k = key()?;
            let from = fs::read(Path::new(&folder).join("locked"))?;
            let (mut to, mut n) = (vec![0; 512], 0);
            let e = unsafe {
                NCryptDecrypt(
                    k,
                    from.as_ptr(),
                    from.len() as u32,
                    null(),
                    to.as_mut_ptr(),
                    512,
                    &mut n,
                    NCRYPT_PAD_PKCS1_FLAG | NCRYPT_SILENT_FLAG,
                )
            };
            println!("taken without asking: {} ({e:08x})", e == 0);
        }
        "remove" => {
            ok("remove", unsafe { NCryptDeleteKey(key()?, 0) })?;
            println!("removed");
        }
        _ => return Err("check, make, open or remove".into()),
    }
    Ok(())
}
