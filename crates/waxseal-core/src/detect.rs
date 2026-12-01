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

fn normalize(p: &str) -> String {
    let p = p.trim().to_lowercase();
    p.strip_suffix(".exe").map(str::to_owned).unwrap_or(p)
}

/// The meeting app that seems to be in a call, if any.
pub fn detect(sig: &Signals) -> Option<&'static str> {
    let procs: Vec<String> = sig.processes.iter().map(|p| normalize(p)).collect();
    let running = |names: &[&str]| procs.iter().any(|p| names.contains(&p.as_str()));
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

/// Running process names, cheaply.
pub fn running_processes() -> Vec<String> {
    let Ok(mut sys) = sysinfo::System::new() else {
        return Vec::new();
    };
    sys.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, true, sysinfo::ProcessRefreshKind::nothing());
    let mut names: Vec<String> = sys.processes().values().map(|p| p.name().to_string_lossy().into_owned()).collect();
    names.sort();
    names.dedup();
    names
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
