//! The library's data: meetings, their transcripts, speakers and notes, and note templates.
//! Everything here is serialised into encrypted records (see `store`).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

const CROCKFORD: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A random id with a prefix, e.g. `m_8F3K…` (16 Crockford base32 chars, 80 bits).
pub fn new_id(prefix: &str) -> String {
    let bytes: [u8; 16] = crate::crypto::random_array().unwrap_or_else(|_| {
        // getrandom failing is fatal elsewhere; fall back to the clock for ids only.
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        t.to_le_bytes()
    });
    let mut s = String::with_capacity(prefix.len() + 17);
    s.push_str(prefix);
    s.push('_');
    for b in bytes {
        s.push(CROCKFORD[(b & 31) as usize] as char);
    }
    s
}

/// Which capture channel a speaker came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    /// The microphone: the person using Waxseal.
    Me,
    /// System audio: everyone on the other end of the call.
    Them,
    /// A single microphone in a room with several people.
    Room,
}

impl Channel {
    pub fn default_label(self) -> &'static str {
        match self {
            Channel::Me => "Me",
            Channel::Them => "Them",
            Channel::Room => "Room",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Speaker {
    /// Stable within a meeting: `me`, `them`, `room`, or `s2`, `s3`… for added speakers.
    pub id: String,
    pub label: String,
    pub channel: Channel,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    pub id: u32,
    pub speaker: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub edited: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    pub at_ms: u64,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MeetingSource {
    /// Recorded live; `app` is the meeting app detected at the time, if any.
    Recorded { app: Option<String>, mic: bool, system: bool },
    /// Imported from an audio file.
    Imported { file_name: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum AudioState {
    None,
    /// Encrypted audio in `audio/<meeting id>.wxa`: 16 kHz, `channels` channels (2 = me/them).
    Stored {
        sample_rate: u32,
        channels: u8,
        duration_ms: u64,
    },
    Deleted {
        at: DateTime<Utc>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum MeetingStatus {
    Recording,
    /// Recording finished; the transcript is catching up.
    Transcribing,
    /// Writing notes with the local model.
    Summarizing,
    Ready,
    /// Something failed; the meeting and whatever was captured are kept.
    Failed {
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActionItem {
    pub task: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    #[serde(default)]
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NoteSection {
    pub id: String,
    pub title: String,
    /// Markdown.
    pub body: String,
}

/// Notes written by the local model (or by hand), in the shape of a template.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notes {
    pub template_id: String,
    pub generated_at: DateTime<Utc>,
    /// The model that wrote them, e.g. `Qwen3 4B Instruct (Q4_K_M)`; `None` when hand-written.
    pub model: Option<String>,
    pub summary: String,
    pub sections: Vec<NoteSection>,
    pub action_items: Vec<ActionItem>,
    pub decisions: Vec<String>,
    pub follow_ups: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Meeting {
    pub id: String,
    pub title: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub duration_ms: u64,
    pub source: MeetingSource,
    /// ISO 639-1 language detected or chosen for the transcript.
    pub language: Option<String>,
    pub template_id: String,
    pub speakers: Vec<Speaker>,
    pub segments: Vec<Segment>,
    pub notes: Option<Notes>,
    /// When the user edits the notes, their Markdown replaces the generated rendering.
    pub notes_markdown: Option<String>,
    pub bookmarks: Vec<Bookmark>,
    pub audio: AudioState,
    pub status: MeetingStatus,
    #[serde(default)]
    pub tags: Vec<String>,
}

impl Meeting {
    pub fn new(title: impl Into<String>, source: MeetingSource, template_id: impl Into<String>, now: DateTime<Utc>) -> Self {
        let room = matches!(&source, MeetingSource::Recorded { system: false, .. } | MeetingSource::Imported { .. });
        let speakers = if room {
            vec![Speaker { id: "room".into(), label: "Room".into(), channel: Channel::Room }]
        } else {
            vec![
                Speaker { id: "me".into(), label: "Me".into(), channel: Channel::Me },
                Speaker { id: "them".into(), label: "Them".into(), channel: Channel::Them },
            ]
        };
        Self {
            id: new_id("m"),
            title: title.into(),
            created_at: now,
            updated_at: now,
            duration_ms: 0,
            source,
            language: None,
            template_id: template_id.into(),
            speakers,
            segments: Vec::new(),
            notes: None,
            notes_markdown: None,
            bookmarks: Vec::new(),
            audio: AudioState::None,
            status: MeetingStatus::Recording,
            tags: Vec::new(),
        }
    }

    #[inline]
    pub fn speaker_label<'a>(&'a self, id: &'a str) -> &'a str {
        self.speakers.iter().find(|s| s.id == id).map(|s| s.label.as_str()).unwrap_or(id)
    }

    #[inline]
    pub fn speaker_for_channel(&self, channel: Channel) -> Option<&Speaker> {
        self.speakers.iter().find(|s| s.channel == channel)
    }

    pub fn next_segment_id(&self) -> u32 {
        self.segments.iter().map(|s| s.id.saturating_add(1)).max().unwrap_or(0)
    }

    /// Words in the transcript, for list details.
    pub fn word_count(&self) -> usize {
        self.segments.iter().map(|s| s.text.split_whitespace().count()).sum()
    }

    #[inline]
    pub fn has_audio(&self) -> bool {
        matches!(self.audio, AudioState::Stored { .. })
    }
}

/// A section of a note template: what the model should write under this heading.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TemplateSection {
    /// Lowercase ASCII `[a-z0-9_]`, unique within the template; used as a JSON key.
    pub id: String,
    pub title: String,
    pub instruction: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Template {
    pub id: String,
    pub name: String,
    /// Who it's for, e.g. "Attorneys".
    pub audience: String,
    pub description: String,
    #[serde(default)]
    pub builtin: bool,
    /// Extra guidance for the whole note: tone, point of view, what to leave out.
    pub style: String,
    /// A line printed above the notes, e.g. "Privileged & confidential".
    #[serde(default)]
    pub header_note: String,
    pub sections: Vec<TemplateSection>,
    pub action_items: bool,
    pub decisions: bool,
    pub follow_ups: bool,
}

impl Template {
    /// Makes `id` a valid section id: lowercase ASCII letters, digits and underscores.
    pub fn section_id(title: &str) -> String {
        let mut id = String::with_capacity(title.len());
        for c in title.chars() {
            if c.is_ascii_alphanumeric() {
                id.push(c.to_ascii_lowercase());
            } else if !id.ends_with('_') && !id.is_empty() {
                id.push('_');
            }
        }
        id.truncate(id.trim_end_matches('_').len());
        if id.is_empty() { "section".into() } else { id }
    }

    /// Ensures section ids are valid and unique (after user edits).
    pub fn normalize(&mut self) {
        let mut seen = std::collections::HashSet::with_capacity(self.sections.len());
        for s in &mut self.sections {
            let mut id = Template::section_id(if s.id.is_empty() { &s.title } else { &s.id });
            if seen.contains(&id) {
                let base = id;
                let mut n = 2u32;
                loop {
                    let candidate = format!("{base}_{n}");
                    if !seen.contains(&candidate) {
                        id = candidate;
                        break;
                    }
                    n += 1;
                }
            }
            seen.insert(id.clone());
            s.id = id;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_prefixed_and_unique() {
        let a = new_id("m");
        let b = new_id("m");
        assert!(a.starts_with("m_") && a.len() == 18);
        assert_ne!(a, b);
    }

    #[test]
    fn section_ids_normalize() {
        assert_eq!(Template::section_id("Subjective (S)"), "subjective_s");
        assert_eq!(Template::section_id("  "), "section");
        let mut t = Template {
            id: "t".into(),
            name: "T".into(),
            audience: String::new(),
            description: String::new(),
            builtin: false,
            style: String::new(),
            header_note: String::new(),
            sections: vec![
                TemplateSection { id: String::new(), title: "Plan".into(), instruction: String::new() },
                TemplateSection { id: "plan".into(), title: "Plan".into(), instruction: String::new() },
            ],
            action_items: true,
            decisions: true,
            follow_ups: true,
        };
        t.normalize();
        assert_eq!(t.sections[0].id, "plan");
        assert_eq!(t.sections[1].id, "plan_2");
    }

    #[test]
    fn meeting_round_trips_through_json() {
        let now = Utc::now();
        let mut m = Meeting::new("Call", MeetingSource::Recorded { app: Some("Zoom".into()), mic: true, system: true }, "general", now);
        m.segments.push(Segment { id: 0, speaker: "me".into(), start_ms: 0, end_ms: 1200, text: "Hello".into(), edited: false });
        let json = serde_json::to_string(&m).unwrap();
        let back: Meeting = serde_json::from_str(&json).unwrap();
        assert_eq!(back, m);
        assert_eq!(back.speaker_label("me"), "Me");
        assert_eq!(back.speakers.len(), 2);
    }
}
