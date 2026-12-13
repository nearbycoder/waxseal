//! Noticing that a call has started, so Waxseal can offer to record it.
//!
//! Signals: which meeting apps are running, and (where the platform says) whether another app
//! is using the microphone. A known in-call helper process (Zoom's `CptHost`) counts on its
//! own; otherwise a meeting app or browser plus a busy microphone does. Nothing is recorded
//! automatically — the app only offers.

/// A known meeting app: display name, process names (lowercase, without `.exe`), and whether
/// the process alone means a call is in progress.
struct Known {
    name: &'static str,
    processes: &'static [&'static str],
    in_call: bool,
}

const KNOWN: &[Known] = &[
    Known { name: "Zoom", processes: &["cpthost"], in_call: true },
    Known { name: "Zoom", processes: &["zoom.us", "zoom", "zoom workplace"], in_call: false },
    Known { name: "Microsoft Teams", processes: &["msteams", "ms-teams", "teams", "microsoft teams", "teams-for-linux"], in_call: false },
    Known { name: "Webex", processes: &["webex", "ciscocollabhost", "webexmta", "atmgr", "cisco webex meetings"], in_call: false },
    Known { name: "FaceTime", processes: &["facetime"], in_call: false },
    Known { name: "Slack", processes: &["slack"], in_call: false },
    Known { name: "Discord", processes: &["discord"], in_call: false },
    Known { name: "Skype", processes: &["skype"], in_call: false },
    Known { name: "GoTo Meeting", processes: &["goto meeting", "gotomeeting", "g2mcomm", "goto"], in_call: false },
    Known { name: "Phone Link", processes: &["phoneexperiencehost"], in_call: false },
];

const BROWSERS: &[&str] =
    &["google chrome", "chrome", "chromium", "safari", "firefox", "microsoft edge", "msedge", "brave browser", "brave", "arc", "opera", "vivaldi"];

/// What the platform reports right now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Signals {
    /// Running process names, any case, with or without `.exe`.
    pub processes: Vec<String>,
    /// Whether some other app is using the microphone; `None` when the platform can't say.
    pub mic_in_use: Option<bool>,
}

fn matches_process_name(raw: &str, target: &str) -> bool {
    let trimmed = raw.trim();
    let stem = match trimmed.len().checked_sub(4) {
        Some(cut) if trimmed.is_char_boundary(cut) && trimmed[cut..].eq_ignore_ascii_case(".exe") => &trimmed[..cut],
        _ => trimmed,
    };
    stem.eq_ignore_ascii_case(target)
}

/// The meeting app that seems to be in a call, if any.
pub fn detect(sig: &Signals) -> Option<&'static str> {
    let running = |names: &[&str]| sig.processes.iter().any(|p| names.iter().any(|n| matches_process_name(p, n)));
    for k in KNOWN.iter().filter(|k| k.in_call) {
        if running(k.processes) {
            return Some(k.name);
        }
    }
    if sig.mic_in_use != Some(true) {
        return None;
    }
    for k in KNOWN.iter().filter(|k| !k.in_call) {
        if running(k.processes) {
            return Some(k.name);
        }
    }
    if running(BROWSERS) {
        return Some("a browser call");
    }
    None
}

/// Reuses a single `sysinfo::System` handle across periodic polls so OS process tables aren't
/// re-initialized every 5 seconds.
pub struct ProcessScanner {
    sys: Option<sysinfo::System>,
}

impl Default for ProcessScanner {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessScanner {
    pub fn new() -> Self {
        Self { sys: sysinfo::System::new().ok() }
    }

    /// Refreshes and detects a live call directly from OS process names with zero per-process
    /// heap allocations on UTF-8 process names.
    pub fn detect(&mut self, mic_in_use: Option<bool>) -> Option<&'static str> {
        let sys = self.sys.as_mut()?;
        sys.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, true, sysinfo::ProcessRefreshKind::nothing());
        let check_apps = mic_in_use == Some(true);
        let mut best_in_call: Option<usize> = None;
        let mut best_app: Option<usize> = None;
        let mut has_browser = false;
        for proc in sys.processes().values() {
            let name = proc.name().to_string_lossy();
            for (idx, k) in KNOWN.iter().enumerate() {
                if k.in_call {
                    if best_in_call.is_none_or(|b| idx < b) && k.processes.iter().any(|n| matches_process_name(&name, n)) {
                        best_in_call = Some(idx);
                        if idx == 0 {
                            return Some(k.name);
                        }
                    }
                } else if check_apps && best_app.is_none_or(|b| idx < b) && k.processes.iter().any(|n| matches_process_name(&name, n)) {
                    best_app = Some(idx);
                }
            }
            if check_apps && !has_browser && best_app.is_none() && BROWSERS.iter().any(|n| matches_process_name(&name, n)) {
                has_browser = true;
            }
        }
        if let Some(idx) = best_in_call {
            return Some(KNOWN[idx].name);
        }
        if !check_apps {
            return None;
        }
        if let Some(idx) = best_app {
            return Some(KNOWN[idx].name);
        }
        has_browser.then_some("a browser call")
    }

    /// Refreshes and returns deduplicated running process names.
    pub fn scan(&mut self) -> Vec<String> {
        let Some(sys) = self.sys.as_mut() else {
            return Vec::new();
        };
        sys.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, true, sysinfo::ProcessRefreshKind::nothing());
        let mut names: Vec<String> = Vec::with_capacity(sys.processes().len());
        names.extend(sys.processes().values().map(|p| p.name().to_string_lossy().into_owned()));
        names.sort_unstable();
        names.dedup();
        names
    }
}

/// Running process names, cheaply.
pub fn running_processes() -> Vec<String> {
    ProcessScanner::new().scan()
}

/// Offers once per call: after an offer, stays quiet until the call has been gone for
/// `quiet_secs`, or while recording.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Detector {
    #[default]
    Idle,
    Offered {
        app: &'static str,
        last_seen: f64,
    },
}

impl Detector {
    /// Feed one observation at time `now` (seconds). Returns the app to offer, at most once
    /// per call.
    pub fn step(&mut self, seen: Option<&'static str>, recording: bool, now: f64, quiet_secs: f64) -> Option<&'static str> {
        match (seen, &*self) {
            (Some(app), Detector::Idle) => {
                *self = Detector::Offered { app, last_seen: now };
                (!recording).then_some(app)
            }
            (Some(app), Detector::Offered { .. }) => {
                *self = Detector::Offered { app, last_seen: now };
                None
            }
            (None, Detector::Offered { last_seen, .. }) if now - last_seen > quiet_secs => {
                *self = Detector::Idle;
                None
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sig(procs: &[&str], mic: Option<bool>) -> Signals {
        Signals { processes: procs.iter().map(|s| s.to_string()).collect(), mic_in_use: mic }
    }

    #[test]
    fn detects_calls() {
        assert_eq!(detect(&sig(&["zoom.us", "CptHost"], None)), Some("Zoom"));
        assert_eq!(detect(&sig(&["Zoom.exe", "CptHost.exe"], Some(false))), Some("Zoom"));
        assert_eq!(detect(&sig(&["zoom.us"], Some(false))), None, "Zoom open but no call");
        assert_eq!(detect(&sig(&["MSTeams"], Some(true))), Some("Microsoft Teams"));
        assert_eq!(detect(&sig(&["Google Chrome"], Some(true))), Some("a browser call"));
        assert_eq!(detect(&sig(&["Google Chrome"], None)), None);
        assert_eq!(detect(&sig(&["Finder"], Some(true))), None);
    }

    #[test]
    fn offers_once_per_call() {
        let mut d = Detector::default();
        assert_eq!(d.step(Some("Zoom"), false, 0.0, 120.0), Some("Zoom"));
        assert_eq!(d.step(Some("Zoom"), false, 5.0, 120.0), None);
        assert_eq!(d.step(None, false, 60.0, 120.0), None);
        assert_eq!(d.step(Some("Zoom"), false, 70.0, 120.0), None, "same call, back after a blip");
        assert_eq!(d.step(None, false, 300.0, 120.0), None);
        assert_eq!(d, Detector::Idle);
        assert_eq!(d.step(Some("Zoom"), true, 310.0, 120.0), None, "already recording");
    }

    #[test]
    fn lists_processes() {
        assert!(!running_processes().is_empty());
    }
}
