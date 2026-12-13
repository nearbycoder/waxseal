//! The watcher that runs for the life of the app: meeting detection (every 5 s, when enabled).
//! The daily update check lives in the backend (`hub.rs`).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rune::AppHandle;
use waxseal_core::detect::{self, Detector};

use super::emit;
use crate::state::{App, Event};

/// Shared switches the UI flips.
#[derive(Clone, Default)]
pub struct Watch {
    pub detect: Arc<AtomicBool>,
    pub recording: Arc<AtomicBool>,
}

pub fn start(handle: AppHandle<App>, watch: Watch, notify: fn(&str)) {
    std::thread::Builder::new()
        .name("waxseal-detect".into())
        .spawn(move || {
            let mut detector = Detector::default();
            let mut scanner = detect::ProcessScanner::new();
            let start = Instant::now();
            loop {
                std::thread::sleep(Duration::from_secs(5));
                if !watch.detect.load(Ordering::Relaxed) {
                    detector = Detector::default();
                    continue;
                }
                let recording = watch.recording.load(Ordering::Relaxed);
                let seen = scanner.detect(if recording { Some(false) } else { mic_in_use() });
                if let Some(app) = detector.step(seen, recording, start.elapsed().as_secs_f64(), 120.0) {
                    notify(app);
                    emit(&handle, Event::MeetingDetected(app.to_owned()));
                }
            }
        })
        .ok();
}

/// Whether another app is using the microphone right now, where the platform can say.
#[cfg(target_os = "macos")]
fn mic_in_use() -> Option<bool> {
    mac::default_input_running_somewhere()
}

#[cfg(target_os = "windows")]
fn contains_ascii_ci(haystack: &str, needle: &[u8]) -> bool {
    haystack.as_bytes().windows(needle.len()).any(|w| w.eq_ignore_ascii_case(needle))
}

#[cfg(target_os = "windows")]
fn mic_in_use() -> Option<bool> {
    // Windows records microphone use per app; `LastUsedTimeStop == 0` means "in use now".
    let base = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
    let root = windows_registry::CURRENT_USER.open(base).ok()?;
    let in_use = |key: &windows_registry::Key| key.get_u64("LastUsedTimeStop").map(|v| v == 0).unwrap_or(false);
    if let Ok(np) = root.open("NonPackaged")
        && let Ok(keys) = np.keys()
    {
        for k in keys {
            if !contains_ascii_ci(&k, b"waxseal")
                && let Ok(sub) = np.open(&k)
                && in_use(&sub)
            {
                return Some(true);
            }
        }
    }
    if let Ok(keys) = root.keys() {
        for k in keys.filter(|k| k != "NonPackaged") {
            if let Ok(sub) = root.open(&k)
                && in_use(&sub)
            {
                return Some(true);
            }
        }
    }
    Some(false)
}

#[cfg(target_os = "linux")]
fn mic_in_use() -> Option<bool> {
    // PulseAudio/PipeWire list every app recording from a source.
    let out = std::process::Command::new("pactl").args(["list", "short", "source-outputs"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(!String::from_utf8_lossy(&out.stdout).trim().is_empty())
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn mic_in_use() -> Option<bool> {
    None
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod mac {
    //! `kAudioDevicePropertyDeviceIsRunningSomewhere` on the default input device.
    use std::ffi::c_void;

    #[repr(C)]
    struct Address {
        selector: u32,
        scope: u32,
        element: u32,
    }

    #[link(name = "CoreAudio", kind = "framework")]
    unsafe extern "C" {
        fn AudioObjectGetPropertyData(
            object: u32,
            address: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: *mut u32,
            data: *mut c_void,
        ) -> i32;
    }

    const fn fourcc(s: &[u8; 4]) -> u32 {
        ((s[0] as u32) << 24) | ((s[1] as u32) << 16) | ((s[2] as u32) << 8) | s[3] as u32
    }

    const SYSTEM_OBJECT: u32 = 1;
    const DEFAULT_INPUT: u32 = fourcc(b"dIn ");
    const RUNNING_SOMEWHERE: u32 = fourcc(b"gone");
    const SCOPE_GLOBAL: u32 = fourcc(b"glob");

    fn get_u32(object: u32, selector: u32) -> Option<u32> {
        let addr = Address { selector, scope: SCOPE_GLOBAL, element: 0 };
        let mut value: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        // SAFETY: a fixed-size u32 out-parameter with its size, per the Core Audio contract.
        let status = unsafe { AudioObjectGetPropertyData(object, &addr, 0, std::ptr::null(), &mut size, (&mut value as *mut u32).cast()) };
        (status == 0).then_some(value)
    }

    pub fn default_input_running_somewhere() -> Option<bool> {
        let device = get_u32(SYSTEM_OBJECT, DEFAULT_INPUT).filter(|d| *d != 0)?;
        get_u32(device, RUNNING_SOMEWHERE).map(|v| v != 0)
    }
}
