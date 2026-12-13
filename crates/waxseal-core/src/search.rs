//! Full-text search across the library, in memory.
//!
//! The library is encrypted on disk, so there is no on-disk index to leak plaintext; the app
//! builds this index after unlocking. Text is folded (lowercase, accents removed) so "resume"
//! finds "Résumé", and matching is by substring, which works for every language, including
//! ones written without spaces. Terms are ANDed; `"quoted phrases"` match as a whole.

use std::collections::HashMap;
use std::ops::Range;

use unicode_normalization::char::{decompose_compatible, is_combining_mark};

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
/// When `map` is `None`, every byte offset in `text` maps 1:1 to the same byte offset in the
/// original string (true for all ASCII text, avoiding an 8× memory overhead).
#[derive(Clone, Debug)]
struct Folded {
    text: String,
    map: Option<Vec<u32>>,
}

impl Folded {
    fn orig_offset(&self, byte: usize) -> usize {
        match &self.map {
            Some(m) => m[byte] as usize,
            None => byte,
        }
    }
}

fn fold(original: &str) -> Folded {
    if original.is_ascii() {
        return Folded { text: original.to_ascii_lowercase(), map: None };
    }
    let mut text = String::with_capacity(original.len());
    let mut map: Vec<u32> = Vec::with_capacity(original.len());
    for (i, c) in original.char_indices() {
        let off = i as u32;
        if c.is_ascii() {
            text.push(c.to_ascii_lowercase());
            map.push(off);
            continue;
        }
        for l in c.to_lowercase() {
            decompose_compatible(l, |d| {
                if is_combining_mark(d) {
                    return;
                }
                let before = text.len();
                text.push(d);
                for _ in before..text.len() {
                    map.push(off);
                }
            });
        }
    }
    Folded { text, map: Some(map) }
}

fn fold_query(q: &str) -> String {
    if q.is_ascii() {
        return q.to_ascii_lowercase();
    }
    let mut text = String::with_capacity(q.len());
    for c in q.chars() {
        if c.is_ascii() {
            text.push(c.to_ascii_lowercase());
            continue;
        }
        for l in c.to_lowercase() {
            decompose_compatible(l, |d| {
                if !is_combining_mark(d) {
                    text.push(d);
                }
            });
        }
    }
    text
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
    by_id: HashMap<String, usize>,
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

/// Splits a query into unique folded terms; quoted phrases stay together.
pub fn terms(query: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = query.trim();
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('"') {
            let (phrase, after) = r.split_once('"').unwrap_or((r, ""));
            let p = fold_query(phrase.trim());
            if !p.is_empty() && !out.contains(&p) {
                out.push(p);
            }
            rest = after.trim_start();
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let w = fold_query(&rest[..end]);
            if !w.is_empty() && !out.contains(&w) {
                out.push(w);
            }
            rest = rest[end..].trim_start();
        }
    }
    out
}

fn doc_for(m: &Meeting) -> Doc {
    let mut units = Vec::with_capacity(1 + m.segments.len() + 8);
    units.push(Unit { field: Field::Title, original: m.title.clone(), folded: fold(&m.title), at_ms: None, speaker: None });
    if let Some(md) = notes::current_notes_markdown(m) {
        for para in md.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
            let trimmed = para.trim_start_matches('#').trim();
            let clean = if trimmed.contains("- [") { trimmed.replace("- [ ] ", "").replace("- [x] ", "") } else { trimmed.to_owned() };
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
        let mut docs = Vec::with_capacity(meetings.len());
        let mut by_id = HashMap::with_capacity(meetings.len());
        for m in meetings {
            let doc = doc_for(m);
            if let Some(&idx) = by_id.get(&doc.meeting_id) {
                docs[idx] = doc;
            } else {
                by_id.insert(doc.meeting_id.clone(), docs.len());
                docs.push(doc);
            }
        }
        Index { docs, by_id }
    }

    /// Re-indexes one meeting after it changes.
    pub fn upsert(&mut self, m: &Meeting) {
        let doc = doc_for(m);
        if let Some(&idx) = self.by_id.get(&doc.meeting_id) {
            self.docs[idx] = doc;
        } else {
            self.by_id.insert(doc.meeting_id.clone(), self.docs.len());
            self.docs.push(doc);
        }
    }

    pub fn remove(&mut self, id: &str) {
        if let Some(idx) = self.by_id.remove(id) {
            self.docs.swap_remove(idx);
            if let Some(moved) = self.docs.get(idx) {
                self.by_id.insert(moved.meeting_id.clone(), idx);
            }
        }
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
        if terms.is_empty() || limit == 0 {
            return Vec::new();
        }
        let newest = self.docs.iter().map(|d| d.created_at).max().unwrap_or(0);
        let single_term = (terms.len() == 1).then(|| terms[0].as_str());
        let mut candidates: Vec<(f32, usize, &Doc, &Unit)> = Vec::new();
        for doc in &self.docs {
            // For multi-term queries, fast-reject meetings missing any term before scoring.
            if single_term.is_none() && !terms.iter().all(|t| doc.units.iter().any(|u| u.folded.text.contains(t.as_str()))) {
                continue;
            }
            let mut best: Option<(f32, &Unit)> = None;
            let mut matches = 0usize;
            let mut score_total = 0.0f32;
            for u in &doc.units {
                let mut unit_score = 0.0f32;
                let mut distinct = 0usize;
                let hay = u.folded.text.as_str();
                if let Some(t) = single_term {
                    let mut n = 0usize;
                    let mut starts = 0usize;
                    for (i, _) in hay.match_indices(t) {
                        n += 1;
                        if is_word_start(hay, i) {
                            starts += 1;
                        }
                    }
                    if n == 0 {
                        continue;
                    }
                    distinct = 1;
                    matches += n;
                    unit_score = n as f32 + starts as f32 * 0.5;
                } else {
                    for t in &terms {
                        let mut n = 0usize;
                        let mut starts = 0usize;
                        for (i, _) in hay.match_indices(t.as_str()) {
                            n += 1;
                            if is_word_start(hay, i) {
                                starts += 1;
                            }
                        }
                        if n > 0 {
                            distinct += 1;
                            matches += n;
                            unit_score += n as f32 + starts as f32 * 0.5;
                        }
                    }
                    if distinct == 0 {
                        continue;
                    }
                }
                let weight = match u.field {
                    Field::Title => 6.0,
                    Field::Notes => 2.0,
                    Field::Transcript => 1.0,
                };
                // Units containing more of the terms make better snippets.
                let s = if single_term.is_some() { unit_score * weight } else { unit_score * weight * (distinct as f32 / terms.len() as f32).powi(2) };
                score_total += unit_score * weight;
                if best.is_none_or(|(b, _)| s > b) {
                    best = Some((s, u));
                }
            }
            let Some((_, unit)) = best else { continue };
            // Newer meetings edge ahead on ties.
            let recency = 1.0 + 0.1 * (1.0 - ((newest - doc.created_at) as f32 / (86_400.0 * 365.0)).clamp(0.0, 1.0));
            candidates.push((score_total * recency, matches, doc, unit));
        }
        let cmp = |a: &(f32, usize, &Doc, &Unit), b: &(f32, usize, &Doc, &Unit)| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal);
        if candidates.len() > limit {
            candidates.select_nth_unstable_by(limit, cmp);
            candidates.truncate(limit);
        }
        candidates.sort_by(cmp);
        candidates
            .into_iter()
            .map(|(score, matches, doc, unit)| {
                let (snippet, highlights) = snippet(unit, &terms, 90);
                Hit {
                    meeting_id: doc.meeting_id.clone(),
                    field: unit.field,
                    snippet,
                    highlights,
                    at_ms: unit.at_ms,
                    speaker: unit.speaker.clone(),
                    score,
                    matches,
                }
            })
            .collect()
    }

    /// Every transcript segment in one meeting that matches, as `(at_ms, snippet, highlights)`.
    pub fn matches_in(&self, meeting_id: &str, query: &str) -> Vec<(u64, String, Vec<Range<usize>>)> {
        let terms = terms(query);
        if terms.is_empty() {
            return Vec::new();
        }
        let Some(&idx) = self.by_id.get(meeting_id) else {
            return Vec::new();
        };
        let doc = &self.docs[idx];
        doc.units
            .iter()
            .filter(|u| u.field == Field::Transcript && terms.iter().any(|t| u.folded.text.contains(t.as_str())))
            .map(|u| {
                let at = u.at_ms.unwrap_or(0);
                let ts = fmt_ts(at);
                let shift = ts.len() + 1;
                let (s, h) = snippet(u, &terms, 120);
                (at, format!("{ts} {s}"), h.into_iter().map(|r| r.start + shift..r.end + shift).collect())
            })
            .collect()
    }
}

/// An excerpt of about `width` characters around the first match, with merged highlight ranges.
fn snippet(u: &Unit, terms: &[String], width: usize) -> (String, Vec<Range<usize>>) {
    let orig = &u.original;
    // Matches in original byte offsets.
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for t in terms {
        for (i, _) in u.folded.text.match_indices(t.as_str()) {
            let start = u.folded.orig_offset(i);
            let last = u.folded.orig_offset(i + t.len() - 1);
            let end = last + orig[last..].chars().next().map_or(1, char::len_utf8);
            ranges.push(start..end);
        }
    }
    ranges.sort_unstable_by_key(|r| (r.start, r.end));
    // Merge overlapping or adjacent highlight ranges in place so renderers never slice backwards.
    let mut write = 0usize;
    for read in 0..ranges.len() {
        let r = ranges[read].clone();
        if write > 0 && r.start <= ranges[write - 1].end {
            ranges[write - 1].end = ranges[write - 1].end.max(r.end);
        } else {
            ranges[write] = r;
            write += 1;
        }
    }
    ranges.truncate(write);
    let first_start = ranges.first().map_or(0, |r| r.start);
    let first_end = ranges.first().map_or(0, |r| r.end);
    // Window start: back up about a third of `width` characters before the first match.
    let mut start = orig[..first_start].char_indices().rev().nth((width / 3).saturating_sub(1)).map_or(0, |(i, _)| i);
    if start > 0 {
        // Prefer starting at a word.
        if let Some(sp) = orig[start..first_start].find(' ') {
            start += sp + 1;
        }
    }
    // Window end: `width` characters from `start`, ensuring the first match is not truncated.
    let mut end = orig[start..].char_indices().nth(width).map_or(orig.len(), |(i, _)| start + i).max(first_end.min(orig.len()));
    if end < orig.len() {
        let floor = first_end.max(start).min(end);
        if let Some(sp) = orig[floor..end].rfind(' ') {
            end = floor + sp;
        }
    }
    let prefix = if start > 0 { "…" } else { "" };
    let suffix = if end < orig.len() { "…" } else { "" };
    let body = &orig[start..end];
    let shift = prefix.len();
    let highlights = ranges.into_iter().filter(|r| r.start >= start && r.end <= end).map(|r| r.start - start + shift..r.end - start + shift).collect();
    let mut out = String::with_capacity(prefix.len() + body.len() + suffix.len());
    out.push_str(prefix);
    out.push_str(body);
    out.push_str(suffix);
    (out, highlights)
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

    #[test]
    fn deduplicates_terms_merges_overlaps_and_keeps_index_consistent() {
        assert_eq!(terms("contract CONTRACT contract"), vec!["contract".to_string()]);
        let a = meeting("One", &["Contractual obligation for contract review."], 2);
        let b = meeting("Two", &["Second meeting about budget."], 1);
        let c = meeting("Three", &["Third meeting about roadmap."], 0);
        let mut idx = Index::build(&[a.clone(), b.clone(), c.clone()]);
        let h = &idx.search("contract contractual", 5)[0];
        // Overlapping highlights ("Contract" inside "Contractual") are merged cleanly.
        assert!(h.highlights.windows(2).all(|w| w[0].end < w[1].start), "{:?}", h.highlights);
        assert_eq!(&h.snippet[h.highlights[0].clone()], "Contractual");

        // Removing a non-last doc keeps swapped doc addressable.
        idx.remove(&a.id);
        assert_eq!(idx.len(), 2);
        assert_eq!(idx.matches_in(&c.id, "roadmap").len(), 1);
        idx.remove(&b.id);
        assert_eq!(idx.matches_in(&c.id, "roadmap").len(), 1);
    }
}
