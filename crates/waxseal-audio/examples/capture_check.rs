//! Captures 4 s of microphone and system audio while playing a quiet test tone, then reports
//! what each source heard. `cargo run -p waxseal-audio --example capture_check`
use std::sync::mpsc;
use std::time::{Duration, Instant};
use waxseal_audio::{Capture, CaptureOptions, Source};

fn main() {
    println!("inputs: {:?} (default {:?})", waxseal_audio::capture::input_devices(), waxseal_audio::capture::default_input_name());
    let (tx, rx) = mpsc::channel();
    let args: Vec<String> = std::env::args().collect();
    let mic_on = !args.iter().any(|a| a == "--no-mic");
    let sys_on = !args.iter().any(|a| a == "--no-system");
    let cap = Capture::start(CaptureOptions { mic_device: None, mic: mic_on, system: sys_on }, tx).expect("capture");
    println!("mic: {:?}\nsystem: {:?}", cap.mic.lock().unwrap(), cap.system.lock().unwrap());
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(800));
        if let Err(e) = waxseal_audio::capture::play_test_tone(1.5) {
            eprintln!("tone: {e}");
        }
    });
    let t = Instant::now();
    let (mut mic, mut sys) = (Vec::new(), Vec::new());
    while t.elapsed() < Duration::from_secs(4) {
        if let Ok(p) = rx.recv_timeout(Duration::from_millis(100)) {
            match p.source {
                Source::Mic => mic.extend(p.samples),
                Source::System => sys.extend(p.samples),
            }
        }
    }
    cap.stop();
    let db = |x: &[f32]| {
        if x.is_empty() { f32::NEG_INFINITY } else { waxseal_audio::vad::db(x) }
    };
    let peak = |x: &[f32]| x.chunks(1600).map(waxseal_audio::vad::db).fold(f32::NEG_INFINITY, f32::max);
    println!("mic: {:.1}s, rms {:.1} dBFS, loudest 100ms {:.1} dBFS", mic.len() as f32 / 16000.0, db(&mic), peak(&mic));
    println!("system: {:.1}s, rms {:.1} dBFS, loudest 100ms {:.1} dBFS", sys.len() as f32 / 16000.0, db(&sys), peak(&sys));
}
