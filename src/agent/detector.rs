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
        // Check for common shell prompts at the end of output.
        let last_line = scrollback.lines().last()?;
        let trimmed = last_line.trim();

        // PowerShell prompt: "PS C:\>" or "PS /home/>"
        if trimmed.starts_with("PS ") && trimmed.ends_with('>') {
            return Some((Agent::Shell, AgentState::Idle));
        }

        // cmd.exe prompt: "C:\Users\SVA>" (path ending with >)
        if trimmed.ends_with('>')
            && (trimmed.contains(':') || trimmed.contains('/'))
            && trimmed.len() > 3
        {
            return Some((Agent::Shell, AgentState::Idle));
        }

        // bash/zsh prompt: ends with "$" or "#" (after trimming)
        if trimmed.ends_with('$') || trimmed.ends_with('#') {
            return Some((Agent::Shell, AgentState::Idle));
        }

        // Also check for "user@host:~$ " pattern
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

        // Cargo test patterns
        if text.contains("running") && text.contains("test") {
            if text.contains("test result:") {
                if text.contains("FAILED") {
                    return Some((Agent::TestRunner, AgentState::Error));
                }
                return Some((Agent::TestRunner, AgentState::Idle));
            }
            // Tests are still running.
            return Some((Agent::TestRunner, AgentState::Working));
        }

        // Generic test framework patterns
        if text.contains("PASS") || text.contains("FAIL") || text.contains("test") {
            if text.contains("...") || text.contains("✓") || text.contains("✗") {
                if text.contains("✗") || text.contains("FAIL") || text.contains("failures:") {
                    return Some((Agent::TestRunner, AgentState::Error));
                }
                return Some((Agent::TestRunner, AgentState::Working));
            }
        }

        // Test completion with summary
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

        // git push/pull/fetch in progress
        if recent.contains("git push") || recent.contains("git pull") || recent.contains("git fetch")
        {
            if recent.contains("Enumerating objects")
                || recent.contains("Counting objects")
                || recent.contains("Compressing objects")
                || recent.contains("Writing objects")
                || recent.contains("remote:")
                || recent.contains("Receiving objects")
            {
                return Some((Agent::Git, AgentState::Working));
            }
        }

        // git status / git diff (quick, idle after completion)
        if recent.contains("git status") || recent.contains("git diff") || recent.contains("git log")
        {
            return Some((Agent::Git, AgentState::Idle));
        }

        // git rebase/merge conflicts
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

        // Cargo build
        if text.contains("Compiling") || text.contains("Building") {
            if text.contains("error[") || text.contains("error:") {
                return Some((Agent::BuildTool, AgentState::Error));
            }
            if text.contains("Finished") {
                return Some((Agent::BuildTool, AgentState::Idle));
            }
            return Some((Agent::BuildTool, AgentState::Working));
        }

        // Make / MSBuild
        if text.contains("make[") || text.contains("MSBuild") {
            if text.contains("Error") || text.contains("error MSB") {
                return Some((Agent::BuildTool, AgentState::Error));
            }
            return Some((Agent::BuildTool, AgentState::Working));
        }

        // npm/yarn build
        if text.contains("npm run build") || text.contains("yarn build") {
            if text.contains("error") || text.contains("failed") {
                return Some((Agent::BuildTool, AgentState::Error));
            }
            return Some((Agent::BuildTool, AgentState::Working));
        }

        None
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

        // Check recent lines for common error patterns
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

        // Check if output seems "active" (multiple non-empty lines = working).
        let active_lines = lines.iter().filter(|l| !l.trim().is_empty()).count();
        if active_lines >= 3 {
            return Some((Agent::Unknown, AgentState::Working));
        }

        None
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
    /// Create a detection chain with the default Phase 2 detector set.
    pub fn default_chain() -> Self {
        Self {
            detectors: vec![
                Box::new(ShellDetector),
                Box::new(TestDetector),
                Box::new(GitDetector),
                Box::new(BuildDetector),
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
        let output = "running 3 tests\ntest a ... FAILED\ntest result: FAILED. 2 passed; 1 failed\n";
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
        let output =
            "   Compiling meper v0.1.0\n   Compiling foo v0.2.0\n";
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
}
