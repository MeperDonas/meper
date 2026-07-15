//! OSC (Operating System Command) sequence parser for terminal metadata.
//!
//! Extracts information from escape sequences emitted by shells and
//! terminal applications. Supported sequences:
//!
//! | OSC | Description         | Example                                      |
//! |-----|---------------------|----------------------------------------------|
//! | 0   | Set window title    | `\x1b]0;my title\x07`                         |
//! | 2   | Set window title    | `\x1b]2;my title\x07`                         |
//! | 7   | Current working dir | `\x1b]7;file://host/C:/Users\x07`             |
//! | 9;4 | Progress indicator  | `\x1b]9;4;3;100\x07` (ConEmu/Windows Terminal)|
//! | 9;9 | CWD (Windows)       | `\x1b]9;9;C:\Users\x07`                       |

/// Metadata extracted from OSC sequences in PTY output.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OscMetadata {
    /// Window or pane title (from OSC 0 or 2).
    pub title: Option<String>,
    /// Current working directory (from OSC 7 or OSC 9;9).
    pub cwd: Option<String>,
    /// Progress percentage 0–100 (from OSC 9;4).
    pub progress: Option<u8>,
}

impl OscMetadata {
    /// Create an empty metadata object.
    pub fn new() -> Self {
        Self::default()
    }

    /// Update metadata from a raw terminal output string.
    ///
    /// Scans for OSC sequences and extracts recognized fields.
    /// Returns `true` if any field was updated.
    pub fn update_from_output(&mut self, output: &str) -> bool {
        let mut updated = false;
        let mut remaining = output;

        while let Some(pos) = remaining.find("\x1b]") {
            let start = pos + 2; // skip ESC ]
            let seq = &remaining[start..];

            // Find the terminator (BEL \x07 or ST \x1b\\)
            let end = seq
                .find('\x07')
                .or_else(|| seq.find("\x1b\\"))
                .unwrap_or(seq.len());

            let content = &seq[..end];
            updated |= self.parse_osc(content);

            // Advance past the processed sequence.
            remaining = &seq[end..];
            if remaining.starts_with('\x07') {
                remaining = &remaining[1..];
            } else if remaining.starts_with("\x1b\\") {
                remaining = &remaining[2..];
            }
        }

        updated
    }

    /// Parse a single OSC content string (without ESC ] prefix or terminator).
    fn parse_osc(&mut self, content: &str) -> bool {
        // Compound OSC codes have format like "9;4" or "9;9" followed by params.
        // Simple codes like "0", "2", "7" are followed by params.
        //
        // Strategy: try compound codes first (code;subcode;params), fall back to
        // simple codes (code;params).

        // Find the first two semicolons to detect compound codes.
        let semi1 = content.find(';');
        let semi2 = semi1.and_then(|s1| content[s1 + 1..].find(';').map(|s2| s1 + 1 + s2));

        // Compound codes: "9;4;state;value" or "9;9;path"
        if let (Some(_s1), Some(s2)) = (semi1, semi2) {
            let compound_code = &content[..s2];
            let compound_params = &content[s2 + 1..];

            match compound_code {
                "9;4" => {
                    // ConEmu progress: state;value
                    if let Some(last_semi) = compound_params.rfind(';') {
                        let value_str = &compound_params[last_semi + 1..];
                        if let Ok(pct) = value_str.parse::<u8>() {
                            self.progress = Some(pct.min(100));
                        }
                    }
                    return true;
                }
                "9;9" => {
                    // Windows-specific CWD notification.
                    self.cwd = Some(compound_params.to_string());
                    return true;
                }
                _ => {
                    // Not a known compound code — fall through to simple parsing.
                }
            }
        }

        // Simple codes: "0", "2", "7", etc.
        if let Some(s1) = semi1 {
            let code = &content[..s1];
            let params = &content[s1 + 1..];

            match code {
                "0" | "2" => {
                    self.title = Some(params.to_string());
                    return true;
                }
                "7" => {
                    // OSC 7: file://hostname/path
                    if let Some(path) = params.strip_prefix("file://") {
                        if let Some(slash) = path.find('/') {
                            let dir = &path[slash..];
                            self.cwd = Some(dir.to_string());
                        } else {
                            self.cwd = Some(path.to_string());
                        }
                    }
                    return true;
                }
                _ => {}
            }
        }

        false
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_osc_0_title() {
        let mut meta = OscMetadata::new();
        let output = "\x1b]0;my window title\x07";
        assert!(meta.update_from_output(output));
        assert_eq!(meta.title.as_deref(), Some("my window title"));
    }

    #[test]
    fn parse_osc_2_title() {
        let mut meta = OscMetadata::new();
        let output = "\x1b]2;another title\x07";
        assert!(meta.update_from_output(output));
        assert_eq!(meta.title.as_deref(), Some("another title"));
    }

    #[test]
    fn parse_osc_7_cwd() {
        let mut meta = OscMetadata::new();
        let output = "\x1b]7;file://DESKTOP/C:/Users/SVA\x07";
        assert!(meta.update_from_output(output));
        assert_eq!(meta.cwd.as_deref(), Some("/C:/Users/SVA"));
    }

    #[test]
    fn parse_osc_9_9_windows_cwd() {
        let mut meta = OscMetadata::new();
        let output = "\x1b]9;9;C:\\Users\\SVA\x07";
        assert!(meta.update_from_output(output));
        assert_eq!(meta.cwd.as_deref(), Some("C:\\Users\\SVA"));
    }

    #[test]
    fn parse_multiple_osc_in_one_output() {
        let mut meta = OscMetadata::new();
        let output = "\x1b]0;title\x07some text\x1b]7;file://host/path\x07more";
        meta.update_from_output(output);
        assert_eq!(meta.title.as_deref(), Some("title"));
        assert_eq!(meta.cwd.as_deref(), Some("/path"));
    }

    #[test]
    fn empty_output_no_change() {
        let mut meta = OscMetadata::new();
        assert!(!meta.update_from_output("hello world"));
        assert!(meta.title.is_none());
    }

    #[test]
    fn osc_9_4_progress() {
        let mut meta = OscMetadata::new();
        meta.update_from_output("\x1b]9;4;1;42\x07");
        assert_eq!(meta.progress, Some(42));
    }
}
