//! RPC client — framed newline reader/writer for JSON-RPC over local socket.
//! (Phase 3 foundation — full implementation in Phase 2.)
//
// Handles request/response pairing and event notification parsing.
// Uses `duplex()`-compatible framing for testability.
