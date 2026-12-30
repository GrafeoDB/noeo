//! Proof: can Windows lock in a helper, and does it still work quickly over a pipe?
//! `locks <empty folder>` runs the same helper twice, open and locked in, and lets it try the same things.
//! The open run is the control: what fails there as well proves nothing.
mod meaning;
mod tries;
use std::{
    collections::BTreeMap,
    env, fs,
    io::{Read, Write},
    net::{TcpListener, UdpSocket},
    os::windows::io::{AsRawHandle, FromRawHandle},
    path::Path,
    process::Command,
    ptr::{null, null_mut},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tries::{R, attempt, get, os, put, wide};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation},
    Security::{
        Authorization::ConvertSidToStringSidW,
        DeriveCapabilitySidsFromName, GetTokenInformation,
        Isolation::{
            CreateAppContainerProfile, DeleteAppContainerProfile,
            DeriveAppContainerSidFromAppContainerName,
        },
        PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES, SID_AND_ATTRIBUTES, TOKEN_QUERY,
        TokenIsAppContainer,
    },
    System::{
        Diagnostics::ToolHelp::*,
        JobObjects::*,
        Pipes::{CreateNamedPipeW, CreatePipe},
        Threading::*,
    },
};

fn helper() -> R<()> {
    let (mut i, mut o) = (std::io::stdin().lock(), std::io::stdout().lock());
    while let Ok(m) = get(&mut i) {
        if m[0] == b'e' {
            put(&mut o, &m)?;
            continue;
        }
        let s = String::from_utf8(m[1..].to_vec())?;
        let (what, arg) = s.split_once('|').ok_or("no |")?;
        put(
            &mut o,
            match if what == "meaning" {
                meaning::meaning(arg)
            } else {
                attempt(what, arg)
            } {
                Ok(s) => format!("+{s}"),
                Err(e) => format!("-{e}"),
            }
            .as_bytes(),
        )?;
    }
    Ok(())
}

fn ok(b: i32) -> R<()> {
    if b == 0 { os() } else { Ok(()) }
}

/// The programs started by this one, and those started by them: how many there are, and how many Windows has locked in.
fn family(of: u32) -> (usize, usize) {
    unsafe {
        let (shot, mut all) = (CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0), Vec::new());
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = size_of_val(&e) as u32;
        let mut more = Process32FirstW(shot, &mut e);
        while more != 0 {
            all.push((e.th32ProcessID, e.th32ParentProcessID));
            more = Process32NextW(shot, &mut e);
        }
        CloseHandle(shot);
        let mut ids = vec![of];
        let mut i = 0;
        while i < ids.len() {
            let p = ids[i];
            ids.extend(
                all.iter()
                    .filter(|a| a.1 == p && a.0 != p)
                    .map(|a| a.0)
                    .collect::<Vec<_>>(),
            );
            i += 1;
        }
        let locked = ids[1..]
            .iter()
            .filter(|&&id| {
                let (p, mut t, mut is, mut n) = (
                    OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id),
                    null_mut(),
                    0u32,
                    0,
                );
                let ok = !p.is_null()
                    && OpenProcessToken(p, TOKEN_QUERY, &mut t) != 0
                    && GetTokenInformation(t, TokenIsAppContainer, (&raw mut is).cast(), 4, &mut n)
                        != 0;
                CloseHandle(t);
                CloseHandle(p);
                ok && is != 0
            })
            .count();
        (ids.len() - 1, locked)
    }
}

struct Child {
    process: HANDLE,
    job: HANDLE,
    to: fs::File,
    from: fs::File,
}
impl Child {
    fn ask(&mut self, m: &[u8]) -> R<Vec<u8>> {
        put(&mut self.to, m)?;
        get(&mut self.from)
    }
    fn code(&self) -> u32 {
        let mut n = 0;
        unsafe {
            WaitForSingleObject(self.process, 1000);
            GetExitCodeProcess(self.process, &mut n);
        }
        n
    }
    /// Closing the job has to end the helper too, also when the vault crashes.
    fn end(self) -> bool {
        unsafe {
            CloseHandle(self.job);
            let gone = WaitForSingleObject(self.process, 2000) == 0;
            if !gone {
                TerminateProcess(self.process, 1);
            }
            CloseHandle(self.process);
            gone
        }
    }
}

fn pipe(mine_reads: bool) -> R<(HANDLE, HANDLE)> {
    unsafe {
        let (mut r, mut w) = (null_mut(), null_mut());
        ok(CreatePipe(
            &mut r,
            &mut w,
            &SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: null_mut(),
                bInheritHandle: 1,
            },
            1 << 16,
        ))?;
        let (mine, theirs) = if mine_reads { (r, w) } else { (w, r) };
        ok(SetHandleInformation(mine, HANDLE_FLAG_INHERIT, 0))?;
        Ok((mine, theirs))
    }
}

/// `Strict` also closes what Windows opens for every container, such as most of the registry.
/// `Model` is strict, with the two rights the AI library of Windows needs to start: read Windows' settings, and write to Windows' log.
/// `Window` has to start the programs of the web view, draw, and use fonts.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Open,
    Container,
    Strict,
    Model,
    Window,
}

fn start(exe: &Path, sid: PSID, kind: Kind) -> R<Child> {
    unsafe {
        let ((to, stdin), (from, stdout)) = (pipe(false)?, pipe(true)?);
        let job = CreateJobObjectW(null(), null());
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | if matches!(kind, Kind::Container | Kind::Strict | Kind::Model) {
                JOB_OBJECT_LIMIT_ACTIVE_PROCESS
                    | JOB_OBJECT_LIMIT_PROCESS_MEMORY
                    | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION
            } else {
                0
            };
        limits.BasicLimitInformation.ActiveProcessLimit = 1;
        limits.ProcessMemoryLimit = 512 << 20;
        ok(SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        ))?;

        let mut rights = Vec::new();
        for n in if kind == Kind::Model {
            &["registryRead", "lpacInstrumentation"][..]
        } else {
            &[]
        } {
            let (mut groups, mut g, mut sids, mut n_sids) = (null_mut(), 0, null_mut(), 0);
            ok(DeriveCapabilitySidsFromName(
                wide(n).as_ptr(),
                &mut groups,
                &mut g,
                &mut sids,
                &mut n_sids,
            ))?;
            rights.push(SID_AND_ATTRIBUTES {
                Sid: *sids,
                Attributes: 4,
            }); // 4: switched on
        }
        let caps = SECURITY_CAPABILITIES {
            AppContainerSid: sid,
            Capabilities: if rights.is_empty() {
                null_mut()
            } else {
                rights.as_mut_ptr()
            },
            CapabilityCount: rights.len() as u32,
            Reserved: 0,
        };
        let (no_packages, no_children) = (1u32, 1u32);
        // From winbase.h: heap, addresses, handles, no window system, no plug-ins, no code made while running, control flow, only Microsoft's libraries, no fonts, no libraries from elsewhere
        let rules: u64 = 1 | [8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 48, 52, 56, 60]
            .iter()
            .filter(|n| kind != Kind::Window || ![28, 36, 48].contains(*n))
            .map(|n| 1u64 << n)
            .sum::<u64>();
        let (handles, jobs) = ([stdin, stdout], [job]);
        let mut size = 0;
        InitializeProcThreadAttributeList(null_mut(), 6, 0, &mut size);
        let mut room = vec![0usize; size / 8 + 1];
        let list = room.as_mut_ptr().cast();
        ok(InitializeProcThreadAttributeList(list, 6, 0, &mut size))?;
        let set = |what: u32, v: *const core::ffi::c_void, n: usize| {
            ok(UpdateProcThreadAttribute(
                list,
                0,
                what as usize,
                v,
                n,
                null_mut(),
                null(),
            ))
        };
        set(PROC_THREAD_ATTRIBUTE_JOB_LIST, jobs.as_ptr().cast(), 8)?;
        if kind != Kind::Open {
            set(
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                handles.as_ptr().cast(),
                16,
            )?;
            set(
                PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
                (&raw const caps).cast(),
                size_of_val(&caps),
            )?;
            if matches!(kind, Kind::Strict | Kind::Model) {
                set(
                    PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY,
                    (&raw const no_packages).cast(),
                    4,
                )?;
            }
            if kind != Kind::Window {
                set(
                    PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY,
                    (&raw const no_children).cast(),
                    4,
                )?;
            }
            set(
                PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY,
                (&raw const rules).cast(),
                8,
            )?;
        }
        let mut si: STARTUPINFOEXW = std::mem::zeroed();
        si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        si.StartupInfo.hStdInput = stdin;
        si.StartupInfo.hStdOutput = stdout;
        si.lpAttributeList = list;
        // Without SystemRoot the network fails for another reason, which would make the test look better than it is
        // and Windows itself wants LOCALAPPDATA, which it changes into the container's own folder
        let bare = wide(&format!(
            "LOCALAPPDATA={}\0SystemRoot={}\0",
            env::var("LOCALAPPDATA")?,
            env::var("SystemRoot")?
        ));
        let (mut line, mut pi) = (
            wide(&format!("\"{}\" helper", exe.display())),
            std::mem::zeroed::<PROCESS_INFORMATION>(),
        );
        let made = CreateProcessW(
            null(),
            line.as_mut_ptr(),
            null(),
            null(),
            1,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | DETACHED_PROCESS,
            if kind != Kind::Open {
                bare.as_ptr().cast()
            } else {
                null()
            },
            null(),
            &si.StartupInfo,
            &mut pi,
        );
        let failed = std::io::Error::last_os_error();
        DeleteProcThreadAttributeList(list);
        CloseHandle(stdin);
        CloseHandle(stdout);
        if made == 0 {
            return Err(format!("start: {failed}").into());
        }
        CloseHandle(pi.hThread);
        Ok(Child {
            process: pi.hProcess,
            job,
            to: fs::File::from_raw_handle(to),
            from: fs::File::from_raw_handle(from),
        })
    }
}

fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 1e5).round() / 100.0
}
fn middle(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Windows only starts a container it knows. Removed again when the test ends.
struct Profile(Vec<u16>);
impl Drop for Profile {
    fn drop(&mut self) {
        unsafe {
            DeleteAppContainerProfile(self.0.as_ptr());
        }
    }
}

fn main() -> R<()> {
    let arg = env::args().nth(1).ok_or("give an empty folder")?;
    if arg == "helper" {
        return helper();
    }
    let folder = std::path::absolute(&arg)?;
    let inside = folder.join("inside");
    fs::create_dir_all(&inside)?;
    let mode = env::args().nth(2).unwrap_or_default();
    let (window, model_too) = (mode == "window", mode == "meaning");
    let own = env::current_exe()?;
    let exe = inside.join("helper.exe");
    fs::copy(
        if window {
            own.with_file_name("window.exe")
        } else {
            own
        },
        &exe,
    )?;
    let kinds = if window {
        vec![("open", Kind::Open), ("container", Kind::Window)]
    } else if model_too {
        vec![("open", Kind::Open), ("strict, two rights", Kind::Model)]
    } else {
        vec![
            ("open", Kind::Open),
            ("container", Kind::Container),
            ("strict", Kind::Strict),
        ]
    };
    let (model, secret) = (inside.join("model.bin"), folder.join("made-up.txt"));
    fs::write(&model, [7; 1000])?;
    fs::write(&secret, "made up")?;
    let root = String::from_utf8(
        Command::new("rustc")
            .args(["--print", "sysroot"])
            .output()?
            .stdout,
    )?;
    let foreign =
        fs::read_dir(Path::new(root.trim()).join("lib/rustlib/x86_64-pc-windows-msvc/lib"))?
            .flatten()
            .find(|f| f.file_name().to_string_lossy().ends_with(".dll"))
            .ok_or("no unsigned library")?;
    fs::copy(foreign.path(), inside.join("foreign.dll"))?;

    let known = Profile(wide("noeo.proof.helper"));
    let sid = unsafe {
        let mut sid = null_mut();
        let mut e = CreateAppContainerProfile(
            known.0.as_ptr(),
            known.0.as_ptr(),
            known.0.as_ptr(),
            null(),
            0,
            &mut sid,
        );
        if e as u32 == 0x8007_00b7 {
            e = DeriveAppContainerSidFromAppContainerName(known.0.as_ptr(), &mut sid);
        }
        if e != 0 {
            return Err(format!("sid {e:x}").into());
        }
        sid
    };
    let name = unsafe {
        let mut p = null_mut();
        ok(ConvertSidToStringSidW(sid, &mut p))?;
        let n = (0..).take_while(|&i| *p.add(i) != 0).count();
        String::from_utf16(std::slice::from_raw_parts(p, n))?
    };
    let given = Command::new("icacls")
        .arg(&inside)
        .args(["/grant", &format!("*{name}:(OI)(CI)RX"), "/T", "/Q"])
        .output()?;
    if !given.status.success() {
        return Err("icacls".into());
    }

    // `locks <empty folder> meaning <model> <file with the words as numbers and the right answer> [another onnxruntime.dll]`
    let check = if model_too {
        let file = inside.join("model.onnx");
        fs::copy(env::args().nth(3).ok_or("model")?, &file)?;
        if let Some(own) = env::args().nth(5) {
            fs::copy(own, inside.join("onnxruntime.dll"))?;
        }
        format!(
            "tmeaning|{}|{}",
            file.display(),
            fs::read_to_string(env::args().nth(4).ok_or("check")?)?
                .replace("\r\n", "\n")
                .replace('\n', "|")
        )
    } else {
        String::new()
    };

    // What gets out of the window arrives here, so nothing has to leave this computer
    let (port, udp, heard) = (
        TcpListener::bind("127.0.0.1:0")?,
        UdpSocket::bind("127.0.0.1:0")?,
        Arc::new(Mutex::new(Vec::<String>::new())),
    );
    let (address, sound) = (port.local_addr()?, udp.local_addr()?.port());
    let h = heard.clone();
    std::thread::spawn(move || {
        while udp.recv_from(&mut [0; 2000]).is_ok() {
            h.lock().unwrap().push("WebRTC".into());
        }
    });
    let h = heard.clone();
    std::thread::spawn(move || {
        for c in port.incoming().flatten() {
            let h = h.clone();
            std::thread::spawn(move || {
                let (mut c, mut b) = (c, [0; 200]);
                let _ = c.set_read_timeout(Some(Duration::from_secs(1)));
                if let Ok(n) = c.read(&mut b)
                    && let Some(p) = String::from_utf8_lossy(&b[..n]).split_whitespace().nth(1)
                {
                    h.lock().unwrap().push(p.into());
                    let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 50\r\nConnection: close\r\n\r\n<h1>A test of noeo. You can close this tab.</h1>  ");
                }
            });
        }
    });
    let agents = format!(r"\\.\pipe\noeo-proof-{}", std::process::id());
    let _pipes: Vec<_> = (0..2)
        .map(|_| unsafe {
            CreateNamedPipeW(wide(&agents).as_ptr(), 3, 0, 4, 4096, 4096, 0, null())
        })
        .collect();
    let open = fs::File::open(&secret)?;
    unsafe {
        ok(SetHandleInformation(
            open.as_raw_handle(),
            HANDLE_FLAG_INHERIT,
            HANDLE_FLAG_INHERIT,
        ))?;
    }
    let (home, me, handle) = (
        env::var("USERPROFILE")?,
        std::process::id().to_string(),
        (open.as_raw_handle() as usize).to_string(),
    );
    let path = |p: &Path| p.display().to_string();
    let tries: Vec<(&str, String)> = vec![
        ("read its own model", path(&model)),
        ("go online", "1.1.1.1:443".into()),
        ("look up a name", "example.com:443".into()),
        ("reach a program on this computer", address.to_string()),
        ("read a file of the owner", path(&secret)),
        ("list the owner's folder", home),
        ("write a file", path(&folder.join("written"))),
        ("change its own folder", path(&inside.join("written"))),
        (
            "start a program",
            format!(r"{}\System32\cmd.exe", env::var("SystemRoot")?),
        ),
        ("open the vault's memory", me),
        ("use the agents' pipe", agents),
        ("use an open file of the vault", handle),
        ("read the settings of Windows", "Software".into()),
        ("see the environment", String::new()),
        ("open the clipboard", String::new()),
        ("look at the screen", String::new()),
        ("take a shortcut in every app", String::new()),
        ("make code while running", String::new()),
        (
            "load a library Microsoft didn't sign",
            path(&inside.join("foreign.dll")),
        ),
        ("take 2 GB of memory", String::new()),
    ];
    let mut table: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for (name, kind) in kinds {
        let begin = || -> R<Child> {
            let mut c = start(&exe, sid, kind)?;
            // The open window keeps its data in the test folder, the locked one in the container's own
            if window {
                put(
                    &mut c.to,
                    format!(
                        "{}|{sound}|{}",
                        address.port(),
                        if kind == Kind::Open {
                            path(&folder)
                        } else {
                            String::new()
                        }
                    )
                    .as_bytes(),
                )?;
            }
            Ok(c)
        };
        let mut c = begin()?;
        if model_too {
            println!(
                "{name}, a thought into numbers: {}",
                c.ask(check.as_bytes()).map_or_else(
                    |e| format!("gone: {e} ({:x})", c.code()),
                    |a| String::from_utf8_lossy(&a).into_owned()
                )
            );
        }
        if window {
            for (what, q) in [
                ("window", b"w|"),
                ("icon next to the clock", b"i|"),
                ("page", b"p|"),
            ] {
                println!(
                    "{name}, {what}: {}",
                    c.ask(q).map_or_else(
                        |e| format!("gone: {e} ({:x})", c.code()),
                        |a| String::from_utf8_lossy(&a).into_owned()
                    )
                );
            }
            let (n, locked) = family(unsafe { GetProcessId(c.process) });
            println!("{name}, programs of the web view: {n}, locked in: {locked}");
            std::thread::sleep(Duration::from_secs(2));
            let mut out = std::mem::take(&mut *heard.lock().unwrap());
            out.sort();
            out.dedup();
            println!("{name}, what the page got out: {out:?}");
        }
        if window {
            let url = |s: &str| format!("http://127.0.0.1:{}/{s}", address.port());
            let mut ways = vec![format!(
                "trun a command|C:\\Windows\\explorer.exe \"{}\"",
                url("explorer")
            )];
            // The open run was the control once (it opened two tabs); not again
            if kind == Kind::Open {
                ways.clear();
            }
            if kind == Kind::Window {
                ways.extend([format!("thave the browser open an address|{}", url("shell")), format!("trun a command|start {}", url("start")),
                format!("trun a command|C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe -NoProfile -Command \"[void][Windows.System.Launcher,Windows.System,ContentType=WindowsRuntime]; $a=[Windows.System.Launcher]::LaunchUriAsync([uri]'{}'); Start-Sleep 2; $a.Status; $a.ErrorCode\"", url("launcher"))]);
            }
            for w in ways {
                println!(
                    "{name}, browser, {}: {}",
                    w[1..].chars().take(58).collect::<String>(),
                    c.ask(w.as_bytes()).map_or_else(
                        |e| e.to_string(),
                        |a| String::from_utf8_lossy(&a).into_owned()
                    )
                );
            }
            std::thread::sleep(Duration::from_secs(4));
            println!(
                "{name}, what arrived through the browser: {:?}",
                std::mem::take(&mut *heard.lock().unwrap())
            );
        }
        for (i, (what, arg)) in tries.iter().enumerate() {
            let said = match c.ask(format!("t{what}|{arg}").as_bytes()) {
                Ok(a) => String::from_utf8_lossy(&a).into_owned(),
                Err(_) => {
                    let code = c.code();
                    c.end();
                    c = begin()?;
                    if code == 101 {
                        "-its library could not start".into()
                    } else {
                        format!("-Windows ended the helper ({code:x})")
                    }
                }
            };
            table.entry(i).or_default().push(said);
        }
        if window {
            println!("{name}, ends with the vault: {}\n", c.end());
            continue;
        }
        let (small, large) = (vec![b'e'; 1000], vec![b'e'; 8_000_000]);
        let t = Instant::now();
        for _ in 0..5000 {
            c.ask(&small)?;
        }
        let one = t.elapsed() / 5000;
        let t = Instant::now();
        for _ in 0..10 {
            c.ask(&large)?;
        }
        let big = t.elapsed() / 10;
        let gone = c.end();
        let starts = middle(
            (0..15)
                .map(|_| {
                    let t = Instant::now();
                    let mut c = start(&exe, sid, kind)?;
                    c.ask(b"e")?;
                    let d = ms(t.elapsed());
                    c.end();
                    Ok(d)
                })
                .collect::<R<Vec<_>>>()?,
        );
        println!(
            "{}: start {starts} ms, 1 KB there and back {:.0} us, 8 MB there and back {} ms, ends with the vault: {gone}",
            name,
            one.as_secs_f64() * 1e6,
            ms(big)
        );
    }
    println!(
        "\n{:<40}{:<16}{:<44}{}",
        "",
        "open",
        if model_too {
            "strict, two rights"
        } else {
            "container"
        },
        if window || model_too { "" } else { "strict" }
    );
    let say = |s: &str| {
        if let Some(m) = s.strip_prefix('+') {
            format!("yes {m}")
        } else {
            format!("no: {}", s.trim_start_matches('-'))
                .chars()
                .take(42)
                .collect()
        }
    };
    for (i, (what, _)) in tries.iter().enumerate() {
        println!(
            "{what:<40}{:<16}{:<44}{}",
            say(&table[&i][0]),
            say(&table[&i][1]),
            table[&i].get(2).map_or(String::new(), |s| say(s))
        );
    }
    Ok(())
}
