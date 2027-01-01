//! WebAssembly binding for the npm package. A call passes a JSON list of strings in and leaves
//! text behind, so no binding generator is needed.
//!
//! The host writes the request to `input(len)`, calls `call()` (0 = ok, 1 = error) and reads
//! `output_len()` bytes at `output_ptr()`.
#![cfg(target_family = "wasm")]

use physiqz::api;
use physiqz::core::error::{err, Error, Result};
use std::cell::RefCell;

thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<String> = const { RefCell::new(String::new()) };
}

#[no_mangle]
pub extern "C" fn input(len: usize) -> *mut u8 {
    INPUT.with_borrow_mut(|b| {
        *b = vec![0; len];
        b.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn output_ptr() -> *const u8 {
    OUTPUT.with_borrow(|s| s.as_ptr())
}

#[no_mangle]
pub extern "C" fn output_len() -> usize {
    OUTPUT.with_borrow(String::len)
}

fn request() -> Result<Vec<String>> {
    INPUT.with_borrow_mut(|b| {
        serde_json::from_slice(&std::mem::take(b)).map_err(|e| Error(e.to_string()))
    })
}

#[no_mangle]
pub extern "C" fn call() -> i32 {
    let (code, text) = match request().and_then(|r| dispatch(&r)) {
        Ok(text) => (0, text),
        Err(e) => (1, e.0),
    };
    OUTPUT.set(text);
    code
}

fn dispatch(request: &[String]) -> Result<String> {
    let parts: Vec<&str> = request.iter().map(String::as_str).collect();
    Ok(match parts[..] {
        ["version"] => physiqz::VERSION.into(),
        ["models"] => api::list_models().to_string(),
        ["model", id] => api::model(id)?.to_string(),
        ["template", id] => api::template(id)?,
        ["check", s] => api::check(s)?.to_string(),
        ["run", s] => api::run(s)?.to_string(),
        ["sweep", s] => api::sweep(s)?.to_string(),
        ["uncertainty", s] => api::uncertainty(s)?.to_string(),
        ["solve", s] => api::solve(s)?.to_string(),
        ["optimize", s] => api::optimize(s)?.to_string(),
        ["map", s] => api::map(s)?.to_string(),
        ["fit", s] => api::fit(s)?.to_string(),
        ["lyapunov", s] => api::lyapunov(s)?.to_string(),
        ["questions", s] => api::questions(s)?.to_string(),
        ["topics", words] => api::topics(words).to_string(),
        ["topic", id] => api::topic(id)?.to_string(),
        ["problem", s] => api::problem(s)?.to_string(),
        ["worked", s, form, language] => api::worked(s, form, language)?,
        ["curve", s, name, from, to, points] => {
            let n = |t: &str| t.parse::<f64>().map_err(|_| Error(format!("'{t}' is not a number")));
            api::curve(s, name, n(from)?, n(to)?, n(points)? as usize)?.to_string()
        }
        ["practice", topic, seed] => api::practice(topic, seed.parse().unwrap_or(1))?.to_string(),
        ["toml", s] => api::to_toml(s)?,
        ["validate"] => api::validate()?.to_string(),
        ["cores"] => api::cores()?.to_string(),
        ["quantities"] => api::quantities()?.to_string(),
        ["constants"] => api::constants()?.to_string(),
        ["convert", quantity, unit] => api::convert(quantity, unit)?.to_string(),
        _ => return err("unknown request"),
    })
}

#[cfg(feature = "cli")]
mod command_line {
    use physiqz::cli::Host;

    #[link(wasm_import_module = "host")]
    extern "C" {
        /// Length of the file, or -1 - (length of the error text). `take` then copies the text.
        fn read(path: *const u8, path_len: usize) -> i32;
        /// 0, or -1 - (length of the error text).
        fn write(path: *const u8, path_len: usize, text: *const u8, len: usize) -> i32;
        fn is_file(path: *const u8, path_len: usize) -> i32;
        fn print(stream: i32, text: *const u8, len: usize);
        /// Value of a variable of the environment, or the system for an empty name; -1 if unset.
        fn variable(name: *const u8, len: usize) -> i32;
        /// Run a program given as a JSON list of strings: its exit code, or -1 - (length of the error text).
        fn start(command: *const u8, len: usize, wait: i32) -> i32;
        fn take(to: *mut u8);
    }

    struct Js;

    fn collect(code: i32) -> Result<String, String> {
        let len = if code < 0 { -1 - code } else { code } as usize;
        let mut buffer = vec![0; len];
        unsafe { take(buffer.as_mut_ptr()) };
        let text = String::from_utf8(buffer).map_err(|_| "the text is not UTF-8".to_string())?;
        if code < 0 { Err(text) } else { Ok(text) }
    }

    impl Host for Js {
        fn read(&self, path: &str) -> Result<String, String> {
            collect(unsafe { read(path.as_ptr(), path.len()) })
        }
        fn write(&self, path: &str, text: &str) -> Result<(), String> {
            match unsafe { write(path.as_ptr(), path.len(), text.as_ptr(), text.len()) } {
                0 => Ok(()),
                code => collect(code).map(|_| ()),
            }
        }
        fn is_file(&self, path: &str) -> bool {
            unsafe { is_file(path.as_ptr(), path.len()) != 0 }
        }
        fn print(&self, text: &str) {
            unsafe { print(1, text.as_ptr(), text.len()) }
        }
        fn print_error(&self, text: &str) {
            unsafe { print(2, text.as_ptr(), text.len()) }
        }
        fn system(&self) -> String {
            self.variable("").unwrap_or_default()
        }
        fn variable(&self, name: &str) -> Option<String> {
            let len = unsafe { variable(name.as_ptr(), name.len()) };
            (len >= 0).then(|| collect(len).ok()).flatten()
        }
        fn program(&self) -> String {
            "npm".into()
        }
        fn start(&self, program: &str, arguments: &[&str], wait: bool) -> Result<i32, String> {
            let list = [&[program], arguments].concat();
            let text = serde_json::to_string(&list).map_err(|e| e.to_string())?;
            match unsafe { start(text.as_ptr(), text.len(), i32::from(wait)) } {
                code if code >= 0 => Ok(code),
                code => collect(code).map(|_| 1),
            }
        }
    }

    /// Run the command line with the arguments in the input; returns the exit code.
    #[no_mangle]
    pub extern "C" fn cli() -> i32 {
        super::request().map_or(2, |args| physiqz::cli::run_on(&Js, args))
    }
}
