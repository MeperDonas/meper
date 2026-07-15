use crate::agent::osc::OscMetadata;
use crate::core::pane_state::{Agent, AgentState};

/// Trait for detecting which agent is running in a pane and its current state.
///
/// Implementations analyze PTY output and OSC metadata to determine
/// the agent type and whether it's idle, working, blocked, or has errored.
pub trait AgentDetector: Send + Sync {
    /// Analyze the given terminal output and OSC metadata.
    ///
    /// Returns `Some((Agent, AgentState))` if a detection was made,
    /// or `None` if the detector cannot determine the agent.
    fn detect(&self, scrollback: &str, osc: &OscMetadata) -> Option<(Agent, AgentState)>;
}

// ---------------------------------------------------------------------------
// Detector implementations
// ---------------------------------------------------------------------------

/// Detects idle shell prompt by looking for command prompts in the output.
pub struct ShellDetector;

impl AgentDetector for ShellDetector {
    fn detect(&self, scrollback: &str, _osc: &OscMetadata) -> Option<(Agent, AgentState)> {
        let last_line = scrollback.lines().last()?;
        let trimmed = last_line.trim();

        if trimmed.starts_with("PS ") && trimmed.ends_with('>') {
            return Some((Agent::Shell, AgentState::Idle));
        }
        if trimmed.ends_with('>')
            && (trimmed.contains(':') || trimmed.contains('/'))
            && trimmed.len() > 3
        {
            return Some((Agent::Shell, AgentState::Idle));
        }
        if trimmed.ends_with('$') || trimmed.ends_with('#') {
            return Some((Agent::Shell, AgentState::Idle));
        }
        if trimmed.contains('@') && (trimmed.ends_with('$') || trimmed.ends_with('#')) {
            return Some((Agent::Shell, AgentState::Idle));
        }

        None
    }
}

/// Detects test runners by examining output for test framework patterns.
pub struct TestDetector;

impl AgentDetector for TestDetector {
    fn detect(&self, scrollback: &str, _osc: &OscMetadata) -> Option<(Agent, AgentState)> {
        let text = scrollback;

        if text.contains("running") && text.contains("test") {
            if text.contains("test result:") {
                if text.contains("FAILED") {
                    return Some((Agent::TestRunner, AgentState::Error));
                }
                return Some((Agent::TestRunner, AgentState::Idle));
            }
            return Some((Agent::TestRunner, AgentState::Working));
        }

        if (text.contains("PASS") || text.contains("FAIL") || text.contains("test"))
            && (text.contains("...") || text.contains("\u{2713}") || text.contains("\u{2717}"))
        {
            if text.contains("\u{2717}") || text.contains("FAIL") || text.contains("failures:") {
                return Some((Agent::TestRunner, AgentState::Error));
            }
            return Some((Agent::TestRunner, AgentState::Working));
        }

        if text.contains("test result: ok") || text.contains("All tests passed") {
            return Some((Agent::TestRunner, AgentState::Idle));
        }

        None
    }
}

/// Detects Git operations in the terminal output.
pub struct GitDetector;

impl AgentDetector for GitDetector {
    fn detect(&self, scrollback: &str, _osc: &OscMetadata) -> Option<(Agent, AgentState)> {
        let last_lines: Vec<&str> = scrollback.lines().rev().take(5).collect();
        let recent = last_lines.join("\n");

        if (recent.contains("git push")
            || recent.contains("git pull")
            || recent.contains("git fetch"))
            && (recent.contains("Enumerating objects")
                || recent.contains("Counting objects")
                || recent.contains("Compressing objects")
                || recent.contains("Writing objects")
                || recent.contains("remote:")
                || recent.contains("Receiving objects"))
        {
            return Some((Agent::Git, AgentState::Working));
        }

        if recent.contains("git status")
            || recent.contains("git diff")
            || recent.contains("git log")
        {
            return Some((Agent::Git, AgentState::Idle));
        }

        if recent.contains("CONFLICT") || recent.contains("merge conflict") {
            return Some((Agent::Git, AgentState::Blocked));
        }

        None
    }
}

/// Detects build tools (cargo build, make, msbuild, etc.).
pub struct BuildDetector;

impl AgentDetector for BuildDetector {
    fn detect(&self, scrollback: &str, _osc: &OscMetadata) -> Option<(Agent, AgentState)> {
        let text = scrollback;

        if text.contains("Compiling") || text.contains("Building") {
            if text.contains("error[") || text.contains("error:") {
                return Some((Agent::BuildTool, AgentState::Error));
            }
            if text.contains("Finished") {
                return Some((Agent::BuildTool, AgentState::Idle));
            }
            return Some((Agent::BuildTool, AgentState::Working));
        }

        if text.contains("make[") || text.contains("MSBuild") {
            if text.contains("Error") || text.contains("error MSB") {
                return Some((Agent::BuildTool, AgentState::Error));
            }
            return Some((Agent::BuildTool, AgentState::Working));
        }

        if text.contains("npm run build") || text.contains("yarn build") {
            if text.contains("error") || text.contains("failed") {
                return Some((Agent::BuildTool, AgentState::Error));
            }
            return Some((Agent::BuildTool, AgentState::Working));
        }

        None
    }
}

/// Detects Node.js / npm / yarn operations.
pub struct NodeDetector;

impl AgentDetector for NodeDetector {
    fn detect(&self, scrollback: &str, _osc: &OscMetadata) -> Option<(Agent, AgentState)> {
        let recent: String = scrollback.lines().rev().take(10).collect::<Vec<_>>().join("\n");
        let lower = recent.to_lowercase();

        if !lower.contains("npm") && !lower.contains("yarn") && !lower.contains("pnpm")
            && !lower.contains("node ")
        {
            return None;
        }

        if lower.contains("error")
            || lower.contains("failed")
            || lower.contains("err!")
        {
            return Some((Agent::Node, AgentState::Error));
        }

        if lower.contains("run ") || lower.contains("install") || lower.contains("build") {
            return Some((Agent::Node, AgentState::Working));
        }

        // npm/yarn just invoked → working.
        Some((Agent::Node, AgentState::Working))
    }
}

/// Detects Python / pip / uv operations.
pub struct PythonDetector;

impl AgentDetector for PythonDetector {
    fn detect(&self, scrollback: &str, _osc: &OscMetadata) -> Option<(Agent, AgentState)> {
        let recent: String = scrollback.lines().rev().take(10).collect::<Vec<_>>().join("\n");
        let lower = recent.to_lowercase();

        if !lower.contains("pip ") && !lower.contains("uv ") && !lower.contains("python")
            && !lower.contains("pytest")
        {
            return None;
        }

        if lower.contains("error") || lower.contains("traceback") || lower.contains("fail") {
            return Some((Agent::Python, AgentState::Error));
        }

        if lower.contains("installing") || lower.contains("collecting") || lower.contains("running")
        {
            return Some((Agent::Python, AgentState::Working));
        }

        Some((Agent::Python, AgentState::Working))
    }
}

/// Detects Rust / cargo operations.
pub struct RustDetector;

impl AgentDetector for RustDetector {
    fn detect(&self, scrollback: &str, _osc: &OscMetadata) -> Option<(Agent, AgentState)> {
        let recent: String = scrollback.lines().rev().take(10).collect::<Vec<_>>().join("\n");
        let lower = recent.to_lowercase();

        if !lower.contains("cargo") && !lower.contains("rustc") {
            return None;
        }

        if lower.contains("error[") || lower.contains("error:") {
            return Some((Agent::Rust, AgentState::Error));
        }

        if lower.contains("compiling") || lower.contains("running") || lower.contains("building") {
            return Some((Agent::Rust, AgentState::Working));
        }

        Some((Agent::Rust, AgentState::Working))
    }
}

/// Detects Docker / container operations.
pub struct DockerDetector;

impl AgentDetector for DockerDetector {
    fn detect(&self, scrollback: &str, _osc: &OscMetadata) -> Option<(Agent, AgentState)> {
        let recent: String = scrollback.lines().rev().take(10).collect::<Vec<_>>().join("\n");
        let lower = recent.to_lowercase();

        if !lower.contains("docker") && !lower.contains("compose") {
            return None;
        }

        if lower.contains("error") || lower.contains("failed") {
            return Some((Agent::Docker, AgentState::Error));
        }

        if lower.contains("pulling") || lower.contains("building") || lower.contains("starting")
            || lower.contains("running")
        {
            return Some((Agent::Docker, AgentState::Working));
        }

        Some((Agent::Docker, AgentState::Working))
    }
}

/// Detects SSH sessions.
pub struct SshDetector;

impl AgentDetector for SshDetector {
    fn detect(&self, scrollback: &str, _osc: &OscMetadata) -> Option<(Agent, AgentState)> {
        let recent: String = scrollback.lines().rev().take(10).collect::<Vec<_>>().join("\n");
        let lower = recent.to_lowercase();

        if !lower.contains("ssh") && !lower.contains("connecting to") {
            return None;
        }

        if lower.contains("connection refused")
            || lower.contains("connection timed out")
            || lower.contains("permission denied")
        {
            return Some((Agent::Ssh, AgentState::Error));
        }

        if lower.contains("connecting") || lower.contains("authenticating") {
            return Some((Agent::Ssh, AgentState::Working));
        }

        // Idle SSH session (prompt on remote host).
        Some((Agent::Ssh, AgentState::Idle))
    }
}

/// Fallback detector that checks output for error indicators.
pub struct GenericDetector;

impl AgentDetector for GenericDetector {
    fn detect(&self, scrollback: &str, _osc: &OscMetadata) -> Option<(Agent, AgentState)> {
        let lines: Vec<&str> = scrollback.lines().rev().take(10).collect();

        if lines.is_empty() {
            return None;
        }

        let has_error = lines.iter().any(|l| {
            let lower = l.to_lowercase();
            lower.contains("error")
                || lower.contains("failed")
                || lower.contains("exception")
                || lower.contains("traceback")
                || lower.contains("panic")
        });

        if has_error {
            return Some((Agent::Unknown, AgentState::Error));
        }

        let active_lines = lines.iter().filter(|l| !l.trim().is_empty()).count();
        if active_lines >= 3 {
            return Some((Agent::Unknown, AgentState::Working));
        }

        None
    }
}

// ---------------------------------------------------------------------------
// Confidence tracker — reduces flicker by requiring 2+ consecutive detections
// ---------------------------------------------------------------------------

/// Tracks consecutive agent detections to reduce state-change flicker.
///
/// The agent only changes when the same new agent is detected
/// 2+ consecutive times. A mismatch resets the counter.
pub struct ConfidenceTracker {
    candidate: Option<Agent>,
    consecutive: u8,
}

impl Default for ConfidenceTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl ConfidenceTracker {
    pub fn new() -> Self {
        Self { candidate: None, consecutive: 0 }
    }

    /// Feed a new detection result. Returns `Some(agent)` if the tracker
    /// is confident enough to report a change, `None` otherwise.
    pub fn observe(&mut self, agent: Agent) -> Option<Agent> {
        if self.candidate == Some(agent) {
            self.consecutive += 1;
        } else {
            self.candidate = Some(agent);
            self.consecutive = 1;
        }

        if self.consecutive >= 2 {
            Some(agent)
        } else {
            None
        }
    }

    /// Reset the tracker (e.g., when a pane is closed).
    pub fn reset(&mut self) {
        self.candidate = None;
        self.consecutive = 0;
    }
}

// ---------------------------------------------------------------------------
// Composite detector
// ---------------------------------------------------------------------------

/// Chains multiple detectors and returns the first positive match.
pub struct DetectionChain {
    detectors: Vec<Box<dyn AgentDetector>>,
}

impl DetectionChain {
    /// Create a detection chain with all built-in detectors.
    pub fn default_chain() -> Self {
        Self {
            detectors: vec![
                Box::new(ShellDetector),
                Box::new(TestDetector),
                Box::new(GitDetector),
                Box::new(BuildDetector),
                Box::new(NodeDetector),
                Box::new(PythonDetector),
                Box::new(RustDetector),
                Box::new(DockerDetector),
                Box::new(SshDetector),
                Box::new(GenericDetector),
            ],
        }
    }

    /// Run all detectors and return the first match.
    pub fn detect(&self, scrollback: &[u8], osc: &OscMetadata) -> (Agent, AgentState) {
        let text = String::from_utf8_lossy(scrollback);

        for detector in &self.detectors {
            if let Some((agent, state)) = detector.detect(&text, osc) {
                return (agent, state);
            }
        }

        (Agent::Unknown, AgentState::Unknown)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_detector_powershell_prompt() {
        let detector = ShellDetector;
        let result = detector.detect("PS C:\\Users> ", &OscMetadata::new());
        assert!(result.is_some());
        assert_eq!(result.unwrap(), (Agent::Shell, AgentState::Idle));
    }

    #[test]
    fn shell_detector_bash_prompt() {
        let detector = ShellDetector;
        let result = detector.detect("user@host:~$ ", &OscMetadata::new());
        assert!(result.is_some());
        assert_eq!(result.unwrap(), (Agent::Shell, AgentState::Idle));
    }

    #[test]
    fn shell_detector_no_prompt() {
        let detector = ShellDetector;
        let result = detector.detect("some random output", &OscMetadata::new());
        assert!(result.is_none());
    }

    #[test]
    fn test_detector_running() {
        let detector = TestDetector;
        let output = "running 10 tests\ntest foo ... ok\ntest bar ... ok\n";
        let result = detector.detect(output, &OscMetadata::new());
        assert!(result.is_some());
        let (agent, state) = result.unwrap();
        assert_eq!(agent, Agent::TestRunner);
        assert_eq!(state, AgentState::Working);
    }

    #[test]
    fn test_detector_failed() {
        let detector = TestDetector;
        let output =
            "running 3 tests\ntest a ... FAILED\ntest result: FAILED. 2 passed; 1 failed\n";
        let result = detector.detect(output, &OscMetadata::new());
        assert!(result.is_some());
        let (agent, state) = result.unwrap();
        assert_eq!(agent, Agent::TestRunner);
        assert_eq!(state, AgentState::Error);
    }

    #[test]
    fn git_detector_working() {
        let detector = GitDetector;
        let output = "$ git push\nEnumerating objects: 5, done.\nCounting objects: 100%\n";
        let result = detector.detect(output, &OscMetadata::new());
        assert!(result.is_some());
        assert_eq!(result.unwrap().0, Agent::Git);
    }

    #[test]
    fn build_detector_compiling() {
        let detector = BuildDetector;
        let output = "   Compiling meper v0.1.0\n   Compiling foo v0.2.0\n";
        let result = detector.detect(output, &OscMetadata::new());
        assert!(result.is_some());
        let (agent, state) = result.unwrap();
        assert_eq!(agent, Agent::BuildTool);
        assert_eq!(state, AgentState::Working);
    }

    #[test]
    fn generic_detector_error() {
        let detector = GenericDetector;
        let output = "$ run-app\nError: connection refused\nStack trace:\n  at main.rs:42\n";
        let result = detector.detect(output, &OscMetadata::new());
        assert!(result.is_some());
        assert_eq!(result.unwrap().1, AgentState::Error);
    }

    #[test]
    fn detection_chain_returns_first_match() {
        let chain = DetectionChain::default_chain();
        let output = b"PS C:\\> ";
        let (agent, state) = chain.detect(output, &OscMetadata::new());
        assert_eq!(agent, Agent::Shell);
        assert_eq!(state, AgentState::Idle);
    }

    #[test]
    fn node_detector_npm_install() {
        let detector = NodeDetector;
        let output = "$ npm install\nadded 42 packages from 36 contributors\n";
        let result = detector.detect(output, &OscMetadata::new());
        assert!(result.is_some());
        assert_eq!(result.unwrap().0, Agent::Node);
    }

    #[test]
    fn python_detector_pip() {
        let detector = PythonDetector;
        let output = "$ pip install requests\nCollecting requests\nInstalling collected packages\n";
        let result = detector.detect(output, &OscMetadata::new());
        assert!(result.is_some());
        assert_eq!(result.unwrap().0, Agent::Python);
    }

    #[test]
    fn rust_detector_cargo() {
        let detector = RustDetector;
        let output = "$ cargo build\n   Compiling my-crate v0.1.0\n";
        let result = detector.detect(output, &OscMetadata::new());
        assert!(result.is_some());
        assert_eq!(result.unwrap().0, Agent::Rust);
    }

    #[test]
    fn docker_detector() {
        let detector = DockerDetector;
        let output = "$ docker compose up\nPulling db (postgres:16)...\nBuilding app...\n";
        let result = detector.detect(output, &OscMetadata::new());
        assert!(result.is_some());
        assert_eq!(result.unwrap().0, Agent::Docker);
    }

    #[test]
    fn ssh_detector() {
        let detector = SshDetector;
        let output = "$ ssh user@host\nConnecting to host...\n";
        let result = detector.detect(output, &OscMetadata::new());
        assert!(result.is_some());
        assert_eq!(result.unwrap().0, Agent::Ssh);
    }

    #[test]
    fn confidence_tracker_requires_two_consecutive() {
        let mut tracker = ConfidenceTracker::new();
        assert_eq!(tracker.observe(Agent::Node), None);
        assert_eq!(tracker.observe(Agent::Node), Some(Agent::Node));
    }

    #[test]
    fn confidence_tracker_resets_on_mismatch() {
        let mut tracker = ConfidenceTracker::new();
        assert_eq!(tracker.observe(Agent::Node), None);
        assert_eq!(tracker.observe(Agent::Python), None);
        assert_eq!(tracker.observe(Agent::Python), Some(Agent::Python));
    }
}
