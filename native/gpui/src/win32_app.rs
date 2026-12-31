//! Win32 desktop launch ergonomics for GUI double-clicks.
//!
//! The shipping binary keeps the console subsystem so CLI invocations
//! (`--bench`, `--capture`, `--help`, terminal runs) retain full stdout/stderr.
//! When launched via Explorer double-click or a shortcut with no CLI arguments,
//! Windows spawns a dedicated single-process console; we detach from it via
//! `FreeConsole()` and show a native `MessageBoxW` dialog if startup fails.

use std::ffi::{OsStr, c_void};

const MB_OK: u32 = 0x0000_0000;
const MB_ICONERROR: u32 = 0x0000_0010;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetConsoleProcessList(lpdw_process_list: *mut u32, dw_process_count: u32) -> u32;
    fn FreeConsole() -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(
        hwnd: *mut c_void,
        lp_text: *const u16,
        lp_caption: *const u16,
        u_type: u32,
    ) -> i32;
}

/// Returns `true` when `args` contains at least one argument after `argv[0]`.
pub(crate) fn has_cli_args_from<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    args.into_iter().nth(1).is_some()
}

/// Returns `true` when the current process received any CLI arguments beyond `argv[0]`.
pub(crate) fn has_cli_args() -> bool {
    has_cli_args_from(std::env::args_os())
}

/// Encodes `s` as null-terminated UTF-16 for Win32 `*W` APIs, replacing embedded
/// NUL code units with spaces so messages are never silently truncated.
pub(crate) fn encode_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16()
        .map(|unit| if unit == 0 { b' ' as u16 } else { unit })
        .chain(std::iter::once(0))
        .collect()
}

/// Decides whether the process should detach from its console given whether CLI
/// arguments were passed and how many processes share the attached console.
pub(crate) fn should_detach_console(has_cli_args: bool, attached_process_count: u32) -> bool {
    !has_cli_args && attached_process_count == 1
}

/// Detaches from the console if this looks like a GUI double-click launch:
/// no CLI arguments and Windows spawned a dedicated single-process console.
///
/// Returns `true` when `FreeConsole()` succeeded and the console was detached.
pub(crate) fn detach_console_if_gui_launch(has_cli_args: bool) -> bool {
    if has_cli_args {
        return false;
    }
    let mut pids = [0u32; 2];
    // SAFETY: `pids` is a valid writable buffer of 2 `u32` values matching `pids.len()`.
    let count = unsafe { GetConsoleProcessList(pids.as_mut_ptr(), pids.len() as u32) };
    if !should_detach_console(has_cli_args, count) {
        return false;
    }
    // SAFETY: Detaching from our own dedicated console violates no Rust memory invariants.
    unsafe { FreeConsole() != 0 }
}

/// Displays a native modal Win32 error dialog (`MB_OK | MB_ICONERROR`) so fatal
/// startup errors remain visible after detaching from the console.
pub(crate) fn show_fatal_error(title: &str, message: &str) {
    let title_w = encode_wide_null(title);
    let body = if message.trim().is_empty() {
        "Application failed to start."
    } else {
        message
    };
    let message_w = encode_wide_null(body);
    // SAFETY: Both pointers reference valid null-terminated UTF-16 buffers for the call duration.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            message_w.as_ptr(),
            title_w.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{encode_wide_null, has_cli_args_from, should_detach_console};

    #[test]
    fn encode_wide_null_handles_empty_ascii_and_unicode() {
        assert_eq!(encode_wide_null(""), vec![0]);

        let ascii = encode_wide_null("Borrowed Sleep");
        assert_eq!(ascii.last(), Some(&0));
        assert_eq!(
            String::from_utf16(&ascii[..ascii.len() - 1]).unwrap(),
            "Borrowed Sleep"
        );

        let unicode = encode_wide_null("Failed — GPU ⚠️");
        assert_eq!(unicode.last(), Some(&0));
        assert_eq!(
            String::from_utf16(&unicode[..unicode.len() - 1]).unwrap(),
            "Failed — GPU ⚠️"
        );
    }

    #[test]
    fn encode_wide_null_replaces_embedded_nuls() {
        let encoded = encode_wide_null("line1\0line2");
        assert_eq!(encoded.last(), Some(&0));
        assert!(!encoded[..encoded.len() - 1].contains(&0));
        assert_eq!(
            String::from_utf16(&encoded[..encoded.len() - 1]).unwrap(),
            "line1 line2"
        );
    }

    #[test]
    fn has_cli_args_from_detects_extra_arguments() {
        assert!(!has_cli_args_from(Vec::<&str>::new()));
        assert!(!has_cli_args_from(["after-the-vows.exe"]));
        assert!(has_cli_args_from(["after-the-vows.exe", "--help"]));
        assert!(has_cli_args_from([
            "after-the-vows.exe",
            "--offline",
            "--bench",
        ]));
    }

    #[test]
    fn should_detach_console_only_on_argless_single_process_console() {
        assert!(should_detach_console(false, 1));
        assert!(!should_detach_console(false, 0));
        assert!(!should_detach_console(false, 2));
        assert!(!should_detach_console(false, 5));
        assert!(!should_detach_console(true, 1));
        assert!(!should_detach_console(true, 2));
    }
}
