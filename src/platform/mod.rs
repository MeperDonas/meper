// Platform-specific defaults, shell configuration, and OSC hooks.
//
// Windows is the primary (and currently only) target.
// Other platforms will be added as needed behind `#[cfg]` gates.

#[cfg(windows)]
pub mod windows;

#[cfg(windows)]
pub use windows as current;
