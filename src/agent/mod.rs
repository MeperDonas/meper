// Agent layer: detection, OSC parsing, and agent lifecycle.
//
// The `Agent` and `AgentState` enums are defined in `core::pane_state`
// because they are fundamental to the pane data model. Detection logic
// lives here and publishes state changes back to the core event loop.

pub mod detector;
pub mod osc;

pub use detector::{AgentDetector, ConfidenceTracker, DetectionChain};
pub use osc::OscMetadata;
