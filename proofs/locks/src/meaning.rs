//! Can a locked-in helper turn a thought into numbers with Microsoft's AI library, the one of Windows or one it brings along? The words arrive as numbers already.
use crate::tries::{R, os, wide};
use std::{
    ffi::{CStr, c_char, c_void},
    ptr::null_mut,
    time::Instant,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};

type P = *mut c_void;
/// The place of each function in the table of onnxruntime_c_api.h, version 17. The table only ever grows at the end.
const MESSAGE: usize = 2;
const ENV: usize = 3;
const SESSION: usize = 7;
const RUN: usize = 9;
const OPTIONS: usize = 10;
const THREADS: usize = 24;
const TENSOR: usize = 49;
const DATA: usize = 51;
const MEMORY: usize = 69;

/// `arg`: the model's file, then the words as numbers, then the right answer, with | in between.
pub fn meaning(arg: &str) -> R<String> {
    let mut parts = arg.split('|');
    let mut part = || parts.next().ok_or("three parts");
    let file = part()?;
    let ids = part()?
        .split(' ')
        .map(str::parse)
        .collect::<Result<Vec<i64>, _>>()?;
    let right = part()?
        .split(' ')
        .map(str::parse)
        .collect::<Result<Vec<f32>, _>>()?;
    let own = std::path::Path::new(file).with_file_name("onnxruntime.dll");
    let library = if own.exists() {
        own.display().to_string()
    } else {
        "onnxruntime.dll".into()
    };
    unsafe {
        let dll = LoadLibraryExW(
            wide(&library).as_ptr(),
            null_mut(),
            if own.exists() {
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR
            } else {
                0
            } | LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if dll.is_null() {
            return os();
        }
        let base: extern "system" fn() -> *const [P; 2] = std::mem::transmute(
            GetProcAddress(dll, c"OrtGetApiBase".as_ptr().cast()).ok_or("no function")?,
        );
        let find: extern "system" fn(u32) -> *const P = std::mem::transmute((*base())[0]);
        let table = find(17);
        if table.is_null() {
            return Err("too old".into());
        }
        let version: extern "system" fn() -> *const c_char = std::mem::transmute((*base())[1]);
        let version = CStr::from_ptr(version()).to_string_lossy();
        let check = |status: P| -> R<()> {
            if status.is_null() {
                return Ok(());
            }
            let say: extern "system" fn(P) -> *const c_char =
                std::mem::transmute(*table.add(MESSAGE));
            Err(CStr::from_ptr(say(status))
                .to_string_lossy()
                .into_owned()
                .into())
        };
        macro_rules! call { ($n:expr, ($($t:ty),*), $($a:expr),*) => { check(std::mem::transmute::<P, extern "system" fn($($t),*) -> P>(*table.add($n))($($a),*))? } }
        let (mut env, mut options, mut session, mut memory) =
            (null_mut(), null_mut(), null_mut(), null_mut());
        let t = Instant::now();
        call!(
            ENV,
            (i32, *const c_char, *mut P),
            3,
            c"noeo".as_ptr(),
            &mut env
        );
        call!(OPTIONS, (*mut P), &mut options);
        call!(THREADS, (P, i32), options, 2);
        call!(
            SESSION,
            (P, *const u16, P, *mut P),
            env,
            wide(file).as_ptr(),
            options,
            &mut session
        );
        call!(MEMORY, (i32, i32, *mut P), 0, 0, &mut memory);
        let opened = t.elapsed();
        let mask = vec![1i64; ids.len()];
        let mut mean = vec![0f32; right.len()];
        let once = |mean: &mut [f32]| -> R<()> {
            let (shape, mut given, mut out, mut data) = (
                [1, ids.len() as i64],
                [null_mut(); 2],
                null_mut(),
                null_mut::<f32>(),
            );
            for (v, g) in [&ids, &mask].into_iter().zip(&mut given) {
                call!(
                    TENSOR,
                    (P, *const i64, usize, *const i64, usize, i32, *mut P),
                    memory,
                    v.as_ptr(),
                    v.len() * 8,
                    shape.as_ptr(),
                    2,
                    7,
                    g
                );
            }
            call!(
                RUN,
                (
                    P,
                    P,
                    *const *const c_char,
                    *const P,
                    usize,
                    *const *const c_char,
                    usize,
                    *mut P
                ),
                session,
                null_mut(),
                [c"input_ids".as_ptr(), c"attention_mask".as_ptr()].as_ptr(),
                given.as_ptr(),
                2,
                [c"last_hidden_state".as_ptr()].as_ptr(),
                1,
                &mut out
            );
            call!(DATA, (P, *mut *mut f32), out, &mut data);
            if data.is_null() {
                return Err("no answer".into());
            }
            // shortcut: every answer stays in memory until the helper ends, release it in the real helper
            mean.fill(0.0);
            for row in std::slice::from_raw_parts(data, ids.len() * right.len()).chunks(right.len())
            {
                for (m, x) in mean.iter_mut().zip(row) {
                    *m += x;
                }
            }
            Ok(())
        };
        once(&mut mean)?;
        let t = Instant::now();
        for _ in 0..100 {
            once(&mut mean)?;
        }
        let each = t.elapsed().as_secs_f64() * 10.0;
        let length = mean.iter().map(|x| x * x).sum::<f32>().sqrt();
        let same = mean.iter().zip(&right).map(|(a, b)| a * b).sum::<f32>() / length;
        Ok(format!(
            "library {version}, same as outside {same:.5}, opens in {} ms, {each:.1} ms a thought",
            opened.as_millis()
        ))
    }
}
