//! Full-text search across the library, in memory.
//!
//! The library is encrypted on disk, so there is no on-disk index to leak plaintext; the app
//! builds this index after unlocking. Text is folded (lowercase, accents removed) so "resume"
//! finds "Résumé", and matching is by substring, which works for every language, including
//! ones written without spaces. Terms are ANDed; `"quoted phrases"` match as a whole.

use std::ops::Range;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::model::Meeting;
use crate::notes;
use crate::transcript::fmt_ts;

/// Where in a meeting a hit was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Title,
    Notes,
    Transcript,
}

/// Folded text with a map back to the original's byte offsets.
#[derive(Clone, Debug)]
struct Folded {
    text: String,
    /// For each byte of `text`, the byte offset in the original it came from.
    map: Vec<usize>,
}

fn fold(original: &str) -> Folded {
    let mut text = String::with_capacity(original.len());
    let mut map = Vec::with_capacity(original.len());
    for (i, c) in original.char_indices() {
        for d in c.to_lowercase().flat_map(|l| l.nfkd().collect::<Vec<_>>()) {
            if is_combining_mark(d) {
                continue;
            }
            let before = text.len();
            text.push(d);
            for _ in before..text.len() {
                map.push(i);
            }
        }
    }
    Folded { text, map }
}

fn fold_query(q: &str) -> String {
    fold(q).text
}

#[derive(Clone, Debug)]
struct Unit {
    field: Field,
    original: String,
    folded: Folded,
    /// Transcript units carry their time and speaker.
    at_ms: Option<u64>,
    speaker: Option<String>,
}

#[derive(Clone, Debug)]
struct Doc {
    meeting_id: String,
    created_at: i64,
    units: Vec<Unit>,
}

#[derive(Default)]
pub struct Index {
    docs: Vec<Doc>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub meeting_id: String,
    pub field: Field,
    /// A short excerpt around the best match.
    pub snippet: String,
    /// Byte ranges in `snippet` to highlight.
    pub highlights: Vec<Range<usize>>,
    /// For transcript hits: where to jump to.
    pub at_ms: Option<u64>,
    pub speaker: Option<String>,
    pub score: f32,
    /// How many places in the meeting match.
    pub matches: usize,
}

/// Splits a query into folded terms; quoted phrases stay together.
pub fn terms(query: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = query.trim();
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('"') {
            let (phrase, after) = r.split_once('"').unwrap_or((r, ""));
            let p = fold_query(phrase.trim());
            if !p.is_empty() {
                out.push(p);
            }
            rest = after.trim_start();
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let w = fold_query(&rest[..end]);
            if !w.is_empty() {
                out.push(w);
            }
            rest = rest[end..].trim_start();
        }
    }
    out
}

fn doc_for(m: &Meeting) -> Doc {
    let mut units = vec![Unit { field: Field::Title, original: m.title.clone(), folded: fold(&m.title), at_ms: None, speaker: None }];
    if let Some(md) = notes::current_notes_markdown(m) {
        for para in md.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
            let clean = para.trim_start_matches('#').trim().replace("- [ ] ", "").replace("- [x] ", "");
            units.push(Unit { field: Field::Notes, folded: fold(&clean), original: clean, at_ms: None, speaker: None });
        }
    }
    for s in &m.segments {
        units.push(Unit {
            field: Field::Transcript,
            original: s.text.clone(),
            folded: fold(&s.text),
            at_ms: Some(s.start_ms),
            speaker: Some(m.speaker_label(&s.speaker).to_owned()),
        });
    }
    Doc { meeting_id: m.id.clone(), created_at: m.created_at.timestamp(), units }
}

fn is_word_start(text: &str, at: usize) -> bool {
    at == 0 || text[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric())
}

impl Index {
    pub fn build(meetings: &[Meeting]) -> Index {
        Index { docs: meetings.iter().map(doc_for).collect() }
    }

    /// Re-indexes one meeting after it changes.
    pub fn upsert(&mut self, m: &Meeting) {
        let doc = doc_for(m);
        match self.docs.iter_mut().find(|d| d.meeting_id == m.id) {
            Some(d) => *d = doc,
            None => self.docs.push(doc),
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.docs.retain(|d| d.meeting_id != id);
    }

    pub fn len(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    /// The best hit per meeting, best first.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Hit> {
        let terms = terms(query);
        if terms.is_empty() {
            return Vec::new();
        }
        let newest = self.docs.iter().map(|d| d.created_at).max().unwrap_or(0);
        let mut hits = Vec::new();
        for doc in &self.docs {
            // Every term must appear somewhere in the meeting.
            if !terms.iter().all(|t| doc.units.iter().any(|u| u.folded.text.contains(t.as_str()))) {
                continue;
            }
            let mut best: Option<(f32, &Unit)> = None;
            let mut matches = 0;
            let mut score_total = 0.0;
            for u in &doc.units {
                let mut unit_score = 0.0;
                let mut distinct = 0;
                for t in &terms {
                    let n = u.folded.text.matches(t.as_str()).count();
                    if n > 0 {
                        distinct += 1;
                        matches += n;
                        let starts = u.folded.text.match_indices(t.as_str()).filter(|(i, _)| is_word_start(&u.folded.text, *i)).count();
                        unit_score += n as f32 + starts as f32 * 0.5;
                    }
                }
                if distinct == 0 {
                    continue;
                }
                let weight = match u.field {
                    Field::Title => 6.0,
                    Field::Notes => 2.0,
                    Field::Transcript => 1.0,
                };
                // Units containing more of the terms make better snippets.
                let s = unit_score * weight * (distinct as f32 / terms.len() as f32).powi(2);
                score_total += unit_score * weight;
                if best.is_none_or(|(b, _)| s > b) {
                    best = Some((s, u));
                }
            }
            let Some((_, unit)) = best else { continue };
            // Newer meetings edge ahead on ties.
            let recency = 1.0 + 0.1 * (1.0 - ((newest - doc.created_at) as f32 / (86_400.0 * 365.0)).clamp(0.0, 1.0));
            let (snippet, highlights) = snippet(unit, &terms, 90);
            hits.push(Hit {
                meeting_id: doc.meeting_id.clone(),
                field: unit.field,
                snippet,
                highlights,
                at_ms: unit.at_ms,
                speaker: unit.speaker.clone(),
                score: score_total * recency,
                matches,
            });
        }
        hits.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        hits.truncate(limit);
        hits
    }

    /// Every transcript segment in one meeting that matches, as `(at_ms, snippet, highlights)`.
    pub fn matches_in(&self, meeting_id: &str, query: &str) -> Vec<(u64, String, Vec<Range<usize>>)> {
        let terms = terms(query);
        let Some(doc) = self.docs.iter().find(|d| d.meeting_id == meeting_id) else {
            return Vec::new();
        };
        doc.units
            .iter()
            .filter(|u| u.field == Field::Transcript && terms.iter().any(|t| u.folded.text.contains(t.as_str())))
            .map(|u| {
                let (s, h) = snippet(u, &terms, 120);
                (
                    u.at_ms.unwrap_or(0),
                    format!("{} {}", fmt_ts(u.at_ms.unwrap_or(0)), s),
                    h.into_iter().map(|r| r.start + fmt_ts(u.at_ms.unwrap_or(0)).len() + 1..r.end + fmt_ts(u.at_ms.unwrap_or(0)).len() + 1).collect(),
                )
            })
            .collect()
    }
}

/// An excerpt of about `width` characters around the first match, with highlight ranges.
fn snippet(u: &Unit, terms: &[String], width: usize) -> (String, Vec<Range<usize>>) {
    let orig = &u.original;
    // Matches in original byte offsets.
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for t in terms {
        for (i, _) in u.folded.text.match_indices(t.as_str()) {
            let start = u.folded.map[i];
            let last = u.folded.map[i + t.len() - 1];
            let end = last + orig[last..].chars().next().map_or(1, char::len_utf8);
            ranges.push(start..end);
        }
    }
    ranges.sort_by_key(|r| r.start);
    let first = ranges.first().map_or(0, |r| r.start);
    // Window start: back up to about a third of the width, at a char boundary.
    let mut start = first.saturating_sub(width / 3);
    while !orig.is_char_boundary(start) {
        start -= 1;
    }
    if start > 0 {
        // Prefer starting at a word.
        if let Some(sp) = orig[start..first].find(' ') {
            start += sp + 1;
        }
    }
    let mut end = (start + width).min(orig.len());
    while !orig.is_char_boundary(end) {
        end += 1;
    }
    if end < orig.len()
        && let Some(sp) = orig[first.max(start)..end].rfind(' ')
    {
        end = first.max(start) + sp;
    }
    let prefix = if start > 0 { "…" } else { "" };
    let suffix = if end < orig.len() { "…" } else { "" };
    let body = &orig[start..end];
    let shift = prefix.len();
    let highlights = ranges.into_iter().filter(|r| r.start >= start && r.end <= end).map(|r| r.start - start + shift..r.end - start + shift).collect();
    (format!("{prefix}{body}{suffix}"), highlights)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MeetingSource, Notes, Segment};
    use chrono::{Duration, Utc};

    fn meeting(title: &str, lines: &[&str], days_ago: i64) -> Meeting {
        let mut m = Meeting::new(title, MeetingSource::Recorded { app: None, mic: true, system: true }, "general", Utc::now() - Duration::days(days_ago));
        for (i, l) in lines.iter().enumerate() {
            m.segments.push(Segment {
                id: i as u32,
                speaker: if i % 2 == 0 { "me".into() } else { "them".into() },
                start_ms: i as u64 * 10_000,
                end_ms: i as u64 * 10_000 + 5000,
                text: (*l).into(),
                edited: false,
            });
        }
        m
    }

    #[test]
    fn finds_across_fields_with_and_semantics() {
        let mut a = meeting("Acme renewal", &["We discussed the indemnification clause.", "Pricing stays flat for 2027."], 3);
        a.notes = Some(Notes {
            template_id: "general".into(),
            generated_at: Utc::now(),
            model: None,
            summary: "Renewal terms agreed.".into(),
            sections: vec![],
            action_items: vec![],
            decisions: vec![],
            follow_ups: vec![],
        });
        let b = meeting("Weekly sync", &["Indemnification came up again briefly."], 1);
        let idx = Index::build(&[a.clone(), b.clone()]);

        let hits = idx.search("indemnification", 10);
        assert_eq!(hits.len(), 2);
        let hits = idx.search("indemnification pricing", 10);
        assert_eq!(hits.len(), 1, "terms are ANDed");
        assert_eq!(hits[0].meeting_id, a.id);
        let hits = idx.search("acme", 10);
        assert_eq!(hits[0].field, Field::Title);
        let hits = idx.search("terms agreed", 10);
        assert_eq!(hits[0].field, Field::Notes);
        assert!(idx.search("\"flat for 2027\"", 10).len() == 1);
        assert!(idx.search("\"2027 flat\"", 10).is_empty());
        assert!(idx.search("   ", 10).is_empty());
    }

    #[test]
    fn folds_case_and_accents_and_highlights_original() {
        let m = meeting("Café review", &["Her RÉSUMÉ lists Zoë's work at the Ångström lab."], 0);
        let idx = Index::build(&[m]);
        let hits = idx.search("resume angstrom", 10);
        assert_eq!(hits.len(), 1);
        let h = &hits[0];
        let marked: Vec<&str> = h.highlights.iter().map(|r| &h.snippet[r.clone()]).collect();
        assert!(marked.contains(&"RÉSUMÉ"), "{marked:?} in {}", h.snippet);
        assert!(marked.contains(&"Ångström"));
        assert_eq!(h.at_ms, Some(0));
        assert_eq!(h.speaker.as_deref(), Some("Me"));
        assert_eq!(idx.search("cafe", 10)[0].field, Field::Title);
    }

    #[test]
    fn works_without_spaces_and_updates() {
        let m = meeting("会議", &["来週の火曜日に契約書を送ります。"], 0);
        let mut idx = Index::build(std::slice::from_ref(&m));
        assert_eq!(idx.search("契約書", 10).len(), 1);
        let mut m2 = m.clone();
        m2.segments[0].text = "No match here.".into();
        idx.upsert(&m2);
        assert!(idx.search("契約書", 10).is_empty());
        idx.remove(&m.id);
        assert!(idx.is_empty());
    }

    #[test]
    fn snippets_are_bounded() {
        let long = format!("{} needle {}", "lorem ipsum ".repeat(40), "dolor sit ".repeat(40));
        let m = meeting("x", &[&long], 0);
        let idx = Index::build(&[m]);
        let h = &idx.search("needle", 1)[0];
        assert!(h.snippet.chars().count() < 110, "{}", h.snippet);
        assert!(h.snippet.starts_with('…') && h.snippet.ends_with('…'));
        assert_eq!(&h.snippet[h.highlights[0].clone()], "needle");
    }
}
