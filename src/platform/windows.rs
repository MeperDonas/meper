//! Windows-specific platform defaults and helpers.

/// Default shell for Windows ConPTY sessions.
///
/// Uses Windows PowerShell 5.1 by default, which exists on every Windows 10+ machine.
/// Users can override in `meper.toml` via `shell = "pwsh.exe"` for PowerShell Core.
pub const DEFAULT_SHELL: &str = "powershell.exe";

/// Default ConPTY dimensions (columns × rows).
pub const DEFAULT_PTY_COLS: u16 = 80;
pub const DEFAULT_PTY_ROWS: u16 = 24;

/// OSC 9;9 sequence prefix used by Windows Terminal and PowerShell to
/// notify the terminal of the current working directory.
pub const OSC_9_9_PREFIX: &str = "\x1b]9;9;";
