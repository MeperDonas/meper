//! Core event loop — re-exported from the server module.
//!
//! The main `EventLoop` now lives in `crate::server::event_loop`.
//! This module provides backward-compatible imports for existing
//! code that expects `crate::core::event_loop::EventLoop`.

pub use crate::server::event_loop::EventLoop;
pub use crate::server::event_loop::key_to_bytes;
