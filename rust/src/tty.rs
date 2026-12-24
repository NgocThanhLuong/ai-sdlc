//! Terminal helpers: hidden input and an interactive confirmation an agent cannot answer.
use crate::sqlite::{Error, Result};
use std::io::{BufRead, IsTerminal, Write};

/// True when both stdin and stderr are a console. Agents run commands with pipes, so this is false for them.
pub fn interactive() -> bool {
    std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

/// Asks the person to retype `expected`. Always false without a console (SEC-11).
pub fn confirm(prompt: &str, expected: &str) -> bool {
    if !interactive() {
        return false;
    }
    eprint!("{prompt} ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).is_ok() && line.trim() == expected
}

/// One line from stdin. On a console the typed characters are not echoed.
pub fn read_secret_line(prompt: &str) -> Result<String> {
    let console = std::io::stdin().is_terminal();
    let mut restore = None;
    if console {
        eprint!("{prompt} ");
        let _ = std::io::stderr().flush();
        restore = echo::off();
    }
    let mut line = String::new();
    let read = std::io::stdin().lock().read_line(&mut line);
    if let Some(r) = restore {
        echo::restore(r);
        eprintln!();
    }
    read.map_err(|e| Error(format!("cannot read the value: {e}")))?;
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

#[cfg(windows)]
mod echo {
    use std::ffi::c_void;
    #[link(name = "kernel32", kind = "raw-dylib")]
    extern "system" {
        fn GetStdHandle(which: u32) -> *mut c_void;
        fn GetConsoleMode(h: *mut c_void, mode: *mut u32) -> i32;
        fn SetConsoleMode(h: *mut c_void, mode: u32) -> i32;
    }
    const STD_INPUT: u32 = -10i32 as u32;
    const ECHO_INPUT: u32 = 0x0004;
    pub type Saved = u32;
    pub fn off() -> Option<Saved> {
        // SAFETY: plain Win32 console calls on the process's own stdin handle.
        unsafe {
            let h = GetStdHandle(STD_INPUT);
            let mut mode = 0;
            if GetConsoleMode(h, &mut mode) == 0 || SetConsoleMode(h, mode & !ECHO_INPUT) == 0 {
                return None;
            }
            Some(mode)
        }
    }
    pub fn restore(mode: Saved) {
        // SAFETY: as above.
        unsafe {
            SetConsoleMode(GetStdHandle(STD_INPUT), mode);
        }
    }
}

#[cfg(not(windows))]
mod echo {
    use std::process::Command;
    pub type Saved = ();
    pub fn off() -> Option<Saved> {
        Command::new("stty").arg("-echo").status().ok().filter(|s| s.success()).map(|_| ())
    }
    pub fn restore(_: Saved) {
        let _ = Command::new("stty").arg("echo").status();
    }
}
