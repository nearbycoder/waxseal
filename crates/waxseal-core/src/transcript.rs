//! Turning raw speech-to-text output into a clean, two-sided transcript.
//!
//! - Whisper's markers (`[BLANK_AUDIO]`, `(music)`) and its well-known hallucinations on
//!   near-silence ("Thanks for watching!") are dropped.
//! - **Echo removal:** without headphones, the microphone also hears the other side through the
//!   speakers, so the same words arrive on both channels. When a "Me" segment overlaps a "Them"
//!   segment in time and mostly shares its words, the "Me" copy is dropped (system audio is the
//!   clean source).

use crate::model::{Channel, Meeting, Segment};

/// `mm:ss`, or `h:mm:ss` past an hour.
pub fn fmt_ts(ms: u64) -> String {
    let s = ms / 1000;
    let (h, m, s) = (s / 3600, (s / 60) % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

/// "47 min", "1 h 05 min", "35 s".
pub fn fmt_duration(ms: u64) -> String {
    let s = ms / 1000;
    if s < 60 {
        format!("{s} s")
    } else if s < 3600 {
        format!("{} min", (s + 30) / 60)
    } else {
        format!("{} h {:02} min", s / 3600, (s % 3600) / 60)
    }
}

const MARKERS: &[&str] = &[
    "[blank_audio]",
    "[silence]",
    "[music]",
    "(music)",
    "[applause]",
    "(applause)",
    "[laughter]",
    "(laughs)",
    "[noise]",
    "(noise)",
    "[inaudible]",
    "♪",
    "*music*",
    "[ music ]",
    "(silence)",
];

const HALLUCINATIONS: &[&str] = &[
    "thank you.",
    "thank you",
    "thanks for watching!",
    "thanks for watching.",
    "thank you for watching.",
    "thank you for watching!",
    "please subscribe.",
    "subtitles by the amara.org community",
    "you",
    "bye.",
    "bye!",
    "okay.",
    "so",
    "the end.",
    "...",
];

/// Cleans one recognised segment; `None` when nothing worth keeping is left.
pub fn clean_text(text: &str, no_speech: f32) -> Option<String> {
    let mut t = text.trim().to_owned();
    for m in MARKERS {
        loop {
            let lower = t.to_lowercase();
            let Some(pos) = lower.find(m) else { break };
            // `find` on the lowercase copy; lengths match for these ASCII-ish markers.
            if pos + m.len() <= t.len() && t.is_char_boundary(pos) && t.is_char_boundary(pos + m.len()) {
                t.replace_range(pos..pos + m.len(), " ");
            } else {
                break;
            }
        }
    }
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = t.trim_matches(|c: char| c == '-' || c.is_whitespace()).to_owned();
    if t.is_empty() || t.chars().all(|c| !c.is_alphanumeric()) {
        return None;
    }
    if no_speech > 0.6 && HALLUCINATIONS.contains(&t.to_lowercase().as_str()) {
        return None;
    }
    Some(collapse_repeats(&t))
}

/// Whisper sometimes loops: "I think so. I think so. I think so. I think so." Keep two.
fn collapse_repeats(t: &str) -> String {
    let sentences: Vec<&str> = t.split_inclusive(['.', '?', '!']).collect();
    if sentences.len() < 4 {
        return t.to_owned();
    }
    let mut out: Vec<&str> = Vec::new();
    let mut run = 0;
    for s in sentences {
        if out.last().is_some_and(|p| p.trim() == s.trim()) {
            run += 1;
            if run >= 2 {
                continue;
            }
        } else {
            run = 0;
        }
        out.push(s);
    }
    out.concat().trim().to_owned()
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect()
}

/// Share of `a`'s words that also appear in `b` (0..1).
pub fn overlap(a: &str, b: &str) -> f32 {
    let wa = words(a);
    if wa.is_empty() {
        return 0.0;
    }
    let wb: std::collections::HashSet<String> = words(b).into_iter().collect();
    wa.iter().filter(|w| wb.contains(*w)).count() as f32 / wa.len() as f32
}

fn overlaps_in_time(a: &Segment, b: &Segment, slack_ms: u64) -> bool {
    a.start_ms <= b.end_ms + slack_ms && b.start_ms <= a.end_ms + slack_ms
}

const ECHO_SIMILARITY: f32 = 0.6;
const ECHO_SLACK_MS: u64 = 1500;

/// Adds a segment, keeping time order and removing echoed copies. Returns false when the
/// segment itself was dropped as an echo.
pub fn insert_segment(meeting: &mut Meeting, mut seg: Segment) -> bool {
    let channel_of = |m: &Meeting, id: &str| m.speakers.iter().find(|s| s.id == id).map(|s| s.channel);
    let ch = channel_of(meeting, &seg.speaker);
    if ch == Some(Channel::Me) {
        let echoed = meeting.segments.iter().any(|o| {
            channel_of(meeting, &o.speaker) == Some(Channel::Them) && overlaps_in_time(&seg, o, ECHO_SLACK_MS) && overlap(&seg.text, &o.text) >= ECHO_SIMILARITY
        });
        if echoed {
            return false;
        }
    } else if ch == Some(Channel::Them) {
        let them = seg.clone();
        let speakers = meeting.speakers.clone();
        meeting.segments.retain(|o| {
            let me = speakers.iter().find(|s| s.id == o.speaker).map(|s| s.channel) == Some(Channel::Me);
            !(me && !o.edited && overlaps_in_time(o, &them, ECHO_SLACK_MS) && overlap(&o.text, &them.text) >= ECHO_SIMILARITY)
        });
    }
    seg.id = meeting.next_segment_id();
    let pos = meeting.segments.partition_point(|s| s.start_ms <= seg.start_ms);
    meeting.segments.insert(pos, seg);
    if let Some(last) = meeting.segments.iter().map(|s| s.end_ms).max() {
        meeting.duration_ms = meeting.duration_ms.max(last);
    }
    true
}

/// A run of consecutive segments by the same speaker, for display.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub speaker: String,
    pub start_ms: u64,
    pub end_ms: u64,
    /// Indices into `meeting.segments`.
    pub segments: Vec<usize>,
}

/// Groups segments into speaker blocks, starting a new block after a 20 s pause.
pub fn blocks(meeting: &Meeting) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    for (i, s) in meeting.segments.iter().enumerate() {
        match out.last_mut() {
            Some(b) if b.speaker == s.speaker && s.start_ms <= b.end_ms + 20_000 => {
                b.end_ms = b.end_ms.max(s.end_ms);
                b.segments.push(i);
            }
            _ => out.push(Block { speaker: s.speaker.clone(), start_ms: s.start_ms, end_ms: s.end_ms, segments: vec![i] }),
        }
    }
    out
}

/// `[mm:ss] Speaker: text` lines, one per block, for prompts and plain exports.
pub fn lines(meeting: &Meeting) -> Vec<String> {
    blocks(meeting)
        .into_iter()
        .map(|b| {
            let text = b.segments.iter().map(|&i| meeting.segments[i].text.as_str()).collect::<Vec<_>>().join(" ");
            format!("[{}] {}: {}", fmt_ts(b.start_ms), meeting.speaker_label(&b.speaker), text)
        })
        .collect()
}

/// The last ~`chars` characters a channel said, as context for the next transcription chunk.
pub fn tail_for(meeting: &Meeting, speaker: &str, chars: usize) -> String {
    let mut out = String::new();
    for s in meeting.segments.iter().rev().filter(|s| s.speaker == speaker) {
        if out.len() >= chars {
            break;
        }
        out = format!("{} {}", s.text, out);
    }
    let out = out.trim().to_owned();
    if out.len() > chars {
        let mut start = out.len() - chars;
        while !out.is_char_boundary(start) {
            start += 1;
        }
        out[start..].to_owned()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MeetingSource;
    use chrono::Utc;

    fn call() -> Meeting {
        Meeting::new("Call", MeetingSource::Recorded { app: None, mic: true, system: true }, "general", Utc::now())
    }

    fn seg(speaker: &str, start: u64, end: u64, text: &str) -> Segment {
        Segment { id: 0, speaker: speaker.into(), start_ms: start, end_ms: end, text: text.into(), edited: false }
    }

    #[test]
    fn timestamps_and_durations() {
        assert_eq!(fmt_ts(65_000), "01:05");
        assert_eq!(fmt_ts(3_725_000), "1:02:05");
        assert_eq!(fmt_duration(35_000), "35 s");
        assert_eq!(fmt_duration(47 * 60_000), "47 min");
        assert_eq!(fmt_duration(65 * 60_000), "1 h 05 min");
    }

    #[test]
    fn cleans_markers_and_hallucinations() {
        assert_eq!(clean_text(" [BLANK_AUDIO] ", 0.1), None);
        assert_eq!(clean_text("Thanks for watching!", 0.9), None);
        assert_eq!(clean_text("Thanks for watching!", 0.1).as_deref(), Some("Thanks for watching!"));
        assert_eq!(clean_text("(music) Let's begin.", 0.0).as_deref(), Some("Let's begin."));
        assert_eq!(clean_text("- ", 0.0), None);
        assert_eq!(clean_text("Yes. Yes. Yes. Yes. Yes. Okay.", 0.0).as_deref(), Some("Yes. Yes. Okay."));
    }

    #[test]
    fn drops_mic_echo_of_system_audio() {
        let mut m = call();
        assert!(insert_segment(&mut m, seg("them", 1000, 4000, "We can deliver the revised draft by Friday.")));
        // The mic heard the same thing through the speakers.
        assert!(!insert_segment(&mut m, seg("me", 1200, 4100, "we can deliver the revised draft by friday")));
        // The user's own words are kept.
        assert!(insert_segment(&mut m, seg("me", 4500, 6000, "Great, Friday works for us.")));
        assert_eq!(m.segments.len(), 2);

        // Echo arriving first is removed when the clean copy lands.
        let mut m = call();
        assert!(insert_segment(&mut m, seg("me", 1200, 4100, "The deposition moved to March ninth.")));
        assert!(insert_segment(&mut m, seg("them", 1000, 4000, "The deposition moved to March ninth.")));
        assert_eq!(m.segments.len(), 1);
        assert_eq!(m.segments[0].speaker, "them");
    }

    #[test]
    fn keeps_order_and_groups_blocks() {
        let mut m = call();
        insert_segment(&mut m, seg("me", 5000, 6000, "Second."));
        insert_segment(&mut m, seg("me", 1000, 2000, "First."));
        insert_segment(&mut m, seg("them", 7000, 8000, "Third."));
        let texts: Vec<_> = m.segments.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, ["First.", "Second.", "Third."]);
        assert_eq!(blocks(&m).len(), 2);
        assert_eq!(lines(&m)[0], "[00:01] Me: First. Second.");
        assert_eq!(m.duration_ms, 8000);
        assert_eq!(tail_for(&m, "me", 100), "First. Second.");
    }
}
