use std::collections::{BTreeSet, HashMap};
use std::io::Read as _;
use std::time::Instant;

use super::markdown::{Block, Inline, MAX_NESTING};
use super::*;

const SAMPLE: &str = "## Summary
Ms. Rivera described the timeline of the dispute…

## Facts as stated
- The contract was signed on **3 March 2026** (Ms. Rivera).
- Delivery was late by six weeks (Mr. Chen).

## Action items
- [ ] Send engagement letter — Me (Friday)
- [x] Request the signed contract — Ms. Rivera

## Transcript
**[00:00] Me:** Thanks for making the time today.

**[00:04] Ms. Rivera:** Of course. Let me start with the timeline.
";

/// Every construct the exporters support, plus a few they degrade.
const KITCHEN_SINK: &str = "# Kitchen sink

Intro with **bold**, *italic*, ***both***, `code`, ~~struck~~ and a [link](https://example.com/a?b=1&c=2).
Line one\\
line two after a hard break.

### A third-level heading

1. First
2. Second
   - nested bullet
   - another *nested* bullet
3. Third

- [ ] open task
- [x] done task

> A quoted remark.
>
> - a list in a quote

```
let x = 1;   // code keeps its spacing
```

---

| Name | Role | Hours |
|:-----|:----:|------:|
| Ms. Rivera | Client | 1.5 |
| Mr. Chen | Opposing counsel | 0.25 |

<div>raw html</div>

![a diagram](https://example.com/x.png)
";

fn meta() -> DocMeta {
    DocMeta {
        title: "Rivera — contract dispute intake".into(),
        subtitle: "Tue 2 Dec 2026 · 47 min · Me, Ms. Rivera".into(),
        header_note: "Privileged & confidential — attorney work product".into(),
        footer: "Exported from Waxseal".into(),
    }
}

/// A long meeting: notes plus a transcript of about `words` words, drawn with a skewed
/// distribution from a vocabulary of a few thousand made-up words (like real speech).
fn long_transcript(words: usize) -> String {
    const SYLLABLES: &[&str] = &["ta", "re", "mon", "li", "ka", "do", "ser", "vi", "na", "pol", "en", "ar", "tis", "mo", "che", "lu", "fra", "gen", "on", "da"];
    let word = |k: usize| -> String {
        let mut k = k;
        let mut w = String::new();
        loop {
            w.push_str(SYLLABLES[k % SYLLABLES.len()]);
            k /= SYLLABLES.len();
            if k == 0 {
                break w;
            }
        }
    };
    let speakers = ["Me", "Ms. Rivera", "Mr. Chen"];
    let mut seed: u64 = 0x5eed;
    let mut next = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize
    };
    let mut md = String::from(SAMPLE);
    md.push_str("\n## Full transcript\n\n");
    let mut count = 0;
    let mut minute = 0;
    while count < words {
        let n = 12 + next() % 110;
        let mut sentence = String::new();
        for i in 0..n {
            let r = next() % 4000;
            let w = word(r * r / 4000);
            if i == 0 {
                let mut chars = w.chars();
                sentence.extend(chars.next().map(|c| c.to_ascii_uppercase()));
                sentence.push_str(chars.as_str());
            } else {
                sentence.push(' ');
                sentence.push_str(&w);
            }
            if i + 1 < n && next() % 9 == 0 {
                sentence.push(if next() % 2 == 0 { ',' } else { '.' });
            }
        }
        let speaker = speakers[next() % speakers.len()];
        md.push_str(&format!("**[{:02}:{:02}] {speaker}:** {sentence}.\n\n", minute / 60, minute % 60));
        minute += 1 + next() % 2;
        count += n;
    }
    md
}

// --- Markdown model ----------------------------------------------------------------------

#[test]
fn parses_the_sample_into_blocks() {
    let blocks = markdown::parse(SAMPLE, true);
    let headings: Vec<String> = blocks
        .iter()
        .filter_map(|b| match b {
            Block::Heading(2, inlines) => Some(markdown::plain(inlines)),
            _ => None,
        })
        .collect();
    assert_eq!(headings, ["Summary", "Facts as stated", "Action items", "Transcript"]);
    let tasks: Vec<Option<bool>> = blocks
        .iter()
        .filter_map(|b| match b {
            Block::List { items, .. } => Some(items.iter().map(|i| i.task).collect::<Vec<_>>()),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(tasks, [None, None, Some(false), Some(true)]);
    let Block::Paragraph(inlines) = &blocks[7] else { panic!("transcript paragraph: {:?}", blocks[7]) };
    assert!(matches!(&inlines[0], Inline::Text(t, s) if t == "[00:00] Me:" && s.bold));
}

#[test]
fn takes_or_drops_a_leading_title_heading() {
    let blocks = markdown::parse("# Rivera intake\n\nBody.", false);
    let (title, rest) = markdown::take_title(blocks.clone(), "");
    assert_eq!(title, "Rivera intake");
    assert_eq!(rest.len(), 1);
    let (title, rest) = markdown::take_title(blocks.clone(), "rivera  INTAKE");
    assert_eq!(title, "rivera  INTAKE");
    assert_eq!(rest.len(), 1, "a heading repeating the title is dropped");
    let (_, rest) = markdown::take_title(blocks, "Something else");
    assert_eq!(rest.len(), 2);
}

#[test]
fn nesting_is_capped() {
    fn depth(blocks: &[Block]) -> usize {
        blocks
            .iter()
            .map(|b| match b {
                Block::Quote(inner) => 1 + depth(inner),
                Block::List { items, .. } => 1 + items.iter().map(|i| depth(&i.blocks)).max().unwrap_or(0),
                _ => 0,
            })
            .max()
            .unwrap_or(0)
    }
    let quotes = format!("{} deep", ">".repeat(5000));
    let blocks = markdown::parse(&quotes, true);
    assert!(depth(&blocks) <= MAX_NESTING, "depth {}", depth(&blocks));
    assert!(text::render(&blocks).contains("deep"));

    let mut lists = String::new();
    for level in 0..40 {
        lists.push_str(&format!("{}- level {level}\n", "  ".repeat(level)));
    }
    let blocks = markdown::parse(&lists, true);
    assert!(depth(&blocks) <= MAX_NESTING);
    let plain = text::render(&blocks);
    assert!(plain.contains("level 0") && plain.contains("level 39"), "{plain}");
}

// --- plain text --------------------------------------------------------------------------

#[test]
fn plain_text_of_the_sample() {
    let expected = "Summary

Ms. Rivera described the timeline of the dispute…

Facts as stated

- The contract was signed on 3 March 2026 (Ms. Rivera).
- Delivery was late by six weeks (Mr. Chen).

Action items

[ ] Send engagement letter — Me (Friday)
[x] Request the signed contract — Ms. Rivera

Transcript

[00:00] Me: Thanks for making the time today.

[00:04] Ms. Rivera: Of course. Let me start with the timeline.";
    assert_eq!(to_plain_text(SAMPLE), expected);
}

#[test]
fn plain_text_of_every_construct() {
    let text = to_plain_text(KITCHEN_SINK);
    for expected in [
        "Kitchen sink\n\nIntro with bold, italic, both, code, ~~struck~~ and a link (https://example.com/a?b=1&c=2). Line one\nline two",
        "1. First\n2. Second\n   - nested bullet\n   - another nested bullet\n3. Third",
        "[ ] open task\n[x] done task",
        "> A quoted remark.\n>\n> - a list in a quote",
        "    let x = 1;   // code keeps its spacing",
        "\n---\n",
        "Name | Role | Hours\nMs. Rivera | Client | 1.5\nMr. Chen | Opposing counsel | 0.25",
        "<div>raw html</div>",
        "a diagram",
    ] {
        assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
    }
    assert!(!text.contains("**") && !text.contains('`') && !text.contains("##"), "{text}");
    assert_eq!(to_plain_text("Ordered from 7:\n\n7. seven\n8. eight"), "Ordered from 7:\n\n7. seven\n8. eight");
    assert_eq!(to_plain_text("<https://example.com>"), "https://example.com");
}

// --- HTML --------------------------------------------------------------------------------

#[test]
fn html_escapes_everything() {
    let md = "Tags <script>alert('x')</script> & `\"quotes\" 'single'` <b>bold?</b>\n\n\
              [click](javascript:alert(1)) [ok](https://example.com/?a=1&b=\"2\")\n\n\
              | <th> | x |\n|---|---|\n| <td> & | y |";
    let meta = DocMeta { title: "A <title> & \"more\"".into(), header_note: "<note>".into(), ..DocMeta::default() };
    let html = to_html(md, &meta);
    assert!(!html.contains("<script") && !html.contains("<b>") && !html.contains("<note>") && !html.contains("<th>"), "{html}");
    // Prose gets typographic quotes; code keeps straight ones, escaped.
    assert!(html.contains("&lt;script&gt;alert(\u{2018}x\u{2019})&lt;/script&gt; &amp; "), "{html}");
    assert!(html.contains("&quot;quotes&quot; &#39;single&#39;"), "{html}");
    assert!(html.contains("A &lt;title&gt; &amp; &quot;more&quot;"), "{html}");
    assert!(!html.contains("javascript:alert(1)\""), "unsafe links are not clickable: {html}");
    assert!(html.contains("href=\"https://example.com/?a=1&amp;b=%222%22\"") || html.contains("href=\"https://example.com/?a=1&amp;b="), "{html}");
    assert!(html.contains("&lt;td&gt; &amp;"), "{html}");
}

#[test]
fn html_uses_inline_styles_only() {
    let html = to_html(KITCHEN_SINK, &meta());
    assert!(html.starts_with("<meta charset=\"utf-8\"><div style=\""));
    assert!(html.ends_with("</div>"));
    for forbidden in ["<script", "<style", "class=", "<link", "<img", "onclick", "<html", "<body"] {
        assert!(!html.contains(forbidden), "{forbidden} in {html}");
    }
    for expected in [
        "Privileged &amp; confidential",
        "<h1 ",
        "<h3 ",
        "<strong>bold</strong>",
        "<em>italic</em>",
        "<s>struck</s>",
        "<code style=",
        "<ol style=",
        "<ul style=",
        "\u{2610}\u{a0}open task",
        "\u{2611}\u{a0}done task",
        "<blockquote style=",
        "<pre style=",
        "<hr style=",
        "<table style=",
        "<th style=\"text-align:center",
        "<td style=\"text-align:right",
        "<br>line two",
        "Exported from Waxseal",
    ] {
        assert!(html.contains(expected), "missing {expected:?} in {html}");
    }
    // Rough tag balance for the elements we open.
    for tag in ["div", "p", "h1", "h3", "ul", "ol", "li", "blockquote", "table", "tr", "td", "th", "a", "strong", "em"] {
        let open = html.matches(&format!("<{tag} ")).count() + html.matches(&format!("<{tag}>")).count();
        let close = html.matches(&format!("</{tag}>")).count();
        assert_eq!(open, close, "<{tag}> balance in {html}");
    }
}

// --- DOCX --------------------------------------------------------------------------------

fn unzip(bytes: &[u8]) -> HashMap<String, String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("a zip file");
    let mut parts = HashMap::new();
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).unwrap();
        let mut text = String::new();
        file.read_to_string(&mut text).expect("UTF-8 part");
        parts.insert(file.name().expect("entry name").into_owned(), text);
    }
    parts
}

/// A small XML well-formedness check: one root, balanced tags, unique and quoted attributes,
/// valid entity references, no stray '<' or '&', no characters XML 1.0 forbids.
fn assert_well_formed(name: &str, xml: &str) {
    let valid_char = |c: char| matches!(c, '\t' | '\n' | '\r') || (c >= ' ' && c != '\u{FFFE}' && c != '\u{FFFF}');
    assert!(xml.chars().all(valid_char), "{name}: forbidden character");
    let check_text = |text: &str| {
        let mut rest = text;
        while let Some(i) = rest.find('&') {
            let after = &rest[i + 1..];
            let end = after.find(';').unwrap_or_else(|| panic!("{name}: bare '&' in {text:?}"));
            let entity = &after[..end];
            let ok = matches!(entity, "amp" | "lt" | "gt" | "quot" | "apos")
                || entity.strip_prefix("#x").is_some_and(|h| !h.is_empty() && h.chars().all(|c| c.is_ascii_hexdigit()))
                || entity.strip_prefix('#').is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()));
            assert!(ok, "{name}: bad entity &{entity};");
            rest = &after[end + 1..];
        }
    };
    let mut rest = xml.trim_start_matches('\u{FEFF}');
    if rest.starts_with("<?xml") {
        rest = &rest[rest.find("?>").expect("end of declaration") + 2..];
    }
    let mut stack: Vec<String> = Vec::new();
    let mut roots = 0;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = &after[after.find("-->").expect("end of comment") + 3..];
        } else if let Some(after) = rest.strip_prefix("</") {
            let end = after.find('>').expect("end of closing tag");
            let tag = after[..end].trim();
            assert_eq!(stack.pop().as_deref(), Some(tag), "{name}: mismatched </{tag}>");
            rest = &after[end + 1..];
        } else if let Some(after) = rest.strip_prefix('<') {
            let end = after.find('>').unwrap_or_else(|| panic!("{name}: unterminated tag"));
            let mut inner = &after[..end];
            let self_closing = inner.ends_with('/');
            if self_closing {
                inner = &inner[..inner.len() - 1];
            }
            let tag_end = inner.find(char::is_whitespace).unwrap_or(inner.len());
            let tag = &inner[..tag_end];
            assert!(!tag.is_empty() && !tag.contains(['<', '&', '"', '\'']), "{name}: bad tag name {tag:?}");
            let mut attrs = inner[tag_end..].trim();
            let mut seen = BTreeSet::new();
            while !attrs.is_empty() {
                let eq = attrs.find('=').unwrap_or_else(|| panic!("{name}: attribute without value in <{tag}>"));
                let attr = attrs[..eq].trim();
                assert!(seen.insert(attr.to_owned()), "{name}: duplicate attribute {attr} in <{tag}>");
                let value_part = attrs[eq + 1..].trim_start();
                let quote = value_part.chars().next().expect("attribute value");
                assert!(quote == '"' || quote == '\'', "{name}: unquoted attribute {attr}");
                let close = value_part[1..].find(quote).expect("closing quote") + 1;
                let value = &value_part[1..close];
                assert!(!value.contains('<'), "{name}: '<' in attribute {attr}");
                check_text(value);
                attrs = value_part[close + 1..].trim_start();
            }
            if stack.is_empty() {
                roots += 1;
            }
            if !self_closing {
                stack.push(tag.to_owned());
            }
            rest = &after[end + 1..];
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            let text = &rest[..end];
            if stack.is_empty() {
                assert!(text.trim().is_empty(), "{name}: text outside the root element");
            }
            check_text(text);
            rest = &rest[end..];
        }
    }
    assert!(stack.is_empty(), "{name}: unclosed {stack:?}");
    assert_eq!(roots, 1, "{name}: expected one root element");
}

/// Attribute values of `attr` anywhere in `xml`.
fn attr_values<'a>(xml: &'a str, attr: &str) -> Vec<&'a str> {
    let needle = format!(" {attr}=\"");
    xml.match_indices(&needle)
        .map(|(i, _)| {
            let start = i + needle.len();
            &xml[start..start + xml[start..].find('"').unwrap()]
        })
        .collect()
}

/// Checks a DOCX package: well-formed parts, every part typed and every reference resolved.
fn assert_valid_docx(bytes: &[u8]) -> HashMap<String, String> {
    let parts = unzip(bytes);
    for (name, xml) in &parts {
        assert_well_formed(name, xml);
    }
    for required in [
        "[Content_Types].xml",
        "_rels/.rels",
        "word/document.xml",
        "word/_rels/document.xml.rels",
        "word/styles.xml",
        "word/numbering.xml",
        "word/settings.xml",
        "word/fontTable.xml",
        "word/footer1.xml",
        "docProps/core.xml",
        "docProps/app.xml",
    ] {
        assert!(parts.contains_key(required), "missing {required}");
    }
    let types = &parts["[Content_Types].xml"];
    for name in parts.keys().filter(|n| !n.ends_with(".rels") && *n != "[Content_Types].xml") {
        assert!(types.contains(&format!("PartName=\"/{name}\"")), "no content type for {name}");
    }
    for part in attr_values(types, "PartName") {
        assert!(parts.contains_key(&part[1..]), "content type for missing part {part}");
    }
    // Relationships point at parts that exist; every r:id used is defined.
    let rels = &parts["word/_rels/document.xml.rels"];
    let ids: Vec<&str> = attr_values(rels, "Id");
    assert_eq!(ids.len(), ids.iter().collect::<BTreeSet<_>>().len(), "duplicate relationship ids");
    for rel in rels.split("<Relationship ").skip(1) {
        let target = attr_values(&format!(" {rel}"), "Target")[0].to_owned();
        if !rel.contains("TargetMode=\"External\"") {
            assert!(parts.contains_key(&format!("word/{target}")), "relationship to missing word/{target}");
        }
    }
    for (name, xml) in parts.iter().filter(|(n, _)| n.starts_with("word/") && n.ends_with(".xml")) {
        for id in attr_values(xml, "r:id") {
            assert!(ids.contains(&id), "{name} uses undefined relationship {id}");
        }
    }
    // Styles and numbering used are defined.
    let styles = &parts["word/styles.xml"];
    let style_ids = attr_values(styles, "w:styleId");
    for (name, xml) in parts.iter().filter(|(n, _)| n.starts_with("word/")) {
        for tag in ["w:pStyle", "w:rStyle"] {
            for (i, _) in xml.match_indices(&format!("<{tag} w:val=\"")) {
                let start = i + tag.len() + 9;
                let id = &xml[start..start + xml[start..].find('"').unwrap()];
                assert!(style_ids.contains(&id), "{name} uses undefined style {id}");
            }
        }
    }
    let numbering = &parts["word/numbering.xml"];
    let defined: Vec<&str> = attr_values(numbering, "w:numId");
    let document = &parts["word/document.xml"];
    for (i, _) in document.match_indices("<w:numId w:val=\"") {
        let start = i + 16;
        let id = &document[start..start + document[start..].find('"').unwrap()];
        assert!(defined.contains(&id), "document uses undefined numbering {id}");
    }
    assert!(numbering.rfind("<w:abstractNum ").unwrap() < numbering.find("<w:num ").unwrap(), "abstractNum elements must precede num elements");
    parts
}

/// The visible text of a WordprocessingML part (runs' w:t, tabs and breaks as whitespace).
fn docx_text(xml: &str) -> String {
    let mut out = String::new();
    for paragraph in xml.split("</w:p>") {
        for (i, _) in paragraph.match_indices("<w:t") {
            let rest = &paragraph[i..];
            if !(rest.starts_with("<w:t>") || rest.starts_with("<w:t ")) {
                continue;
            }
            let start = rest.find('>').unwrap() + 1;
            let end = rest.find("</w:t>").unwrap();
            out.push_str(&rest[start..end]);
        }
        out.push('\n');
    }
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}

#[test]
fn docx_of_the_sample_is_a_valid_package() {
    let parts = assert_valid_docx(&to_docx(SAMPLE, &meta()).unwrap());
    let text = docx_text(&parts["word/document.xml"]);
    for expected in [
        "Rivera — contract dispute intake",
        "Tue 2 Dec 2026 · 47 min · Me, Ms. Rivera",
        "Summary",
        "Ms. Rivera described the timeline of the dispute…",
        "The contract was signed on 3 March 2026 (Ms. Rivera).",
        "\u{2610}Send engagement letter — Me (Friday)",
        "\u{2611}Request the signed contract — Ms. Rivera",
        "[00:04] Ms. Rivera:",
    ] {
        assert!(text.contains(expected), "missing {expected:?} in {text}");
    }
    let document = &parts["word/document.xml"];
    assert!(document.contains("<w:pStyle w:val=\"Title\"/>") && document.contains("<w:pStyle w:val=\"Heading2\"/>"));
    assert!(document.contains("<w:headerReference") && document.contains("<w:footerReference"));
    assert!(document.contains("<w:pgSz w:w=\"12240\" w:h=\"15840\"/>"), "US Letter");
    assert!(docx_text(&parts["word/header1.xml"]).contains("Privileged & confidential — attorney work product"));
    let footer = &parts["word/footer1.xml"];
    assert!(footer.contains(" PAGE ") && footer.contains(" NUMPAGES ") && docx_text(footer).contains("Exported from Waxseal"));
    assert!(parts["docProps/core.xml"].contains("<dc:title>Rivera — contract dispute intake</dc:title>"));
    for font in ["Newsreader", "Inter", "IBM Plex Mono"] {
        assert!(parts["word/styles.xml"].contains(&format!("w:ascii=\"{font}\"")), "{font} in styles");
    }
    assert!(parts["word/fontTable.xml"].contains("<w:altName w:val=\"Georgia,Times New Roman\"/>"));
}

#[test]
fn docx_escapes_text_and_drops_forbidden_characters() {
    let md = "Tags <script> & `\"quotes\" 'apostrophes'` \u{1}\u{8}\u{b}\u{c}\u{FFFE} [link](https://example.com/?a=1&b=2)\n\n| <a> | b & c |\n|---|---|\n| \"x\" | 'y' |";
    let meta = DocMeta { title: "<Title> & co".into(), subtitle: "a\u{7}b".into(), header_note: "<&>\"'".into(), footer: "1 < 2".into() };
    let parts = assert_valid_docx(&to_docx(md, &meta).unwrap());
    let document = &parts["word/document.xml"];
    assert!(document.contains("&lt;script&gt; &amp; ") && document.contains("&quot;quotes&quot; &#39;apostrophes&#39;"), "{document}");
    assert!(document.contains("xml:space=\"preserve\""));
    assert!(docx_text(document).contains("<Title> & co"));
    assert!(parts["word/_rels/document.xml.rels"].contains("Target=\"https://example.com/?a=1&amp;b=2\" TargetMode=\"External\""));
    assert!(docx_text(&parts["word/header1.xml"]).contains("<&>\"'"));
}

#[test]
fn docx_lists_tables_and_tasks() {
    let parts = assert_valid_docx(&to_docx(KITCHEN_SINK, &meta()).unwrap());
    let document = &parts["word/document.xml"];
    let numbering = &parts["word/numbering.xml"];
    assert!(document.contains("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"2\"/></w:numPr>"), "ordered list");
    assert!(document.contains("<w:numPr><w:ilvl w:val=\"1\"/><w:numId w:val=\"1\"/></w:numPr>"), "nested bullets");
    assert!(numbering.contains("<w:startOverride w:val=\"1\"/>"));
    assert!(document.contains("<w:tblHeader/>") && document.contains("<w:gridCol "));
    assert!(document.contains("<w:jc w:val=\"center\"/>") && document.contains("<w:jc w:val=\"right\"/>"));
    assert!(document.contains("<w:hyperlink r:id=\"rIdLink1\""));
    assert!(document.contains("<w:strike/>") && document.contains("<w:pStyle w:val=\"Quote\"/>"));
    assert!(document.contains("<w:pStyle w:val=\"Code\"/>") && document.contains("let x = 1;   // code keeps its spacing"));
    let text = docx_text(document);
    assert!(text.contains("\u{2610}open task") && text.contains("\u{2611}done task"), "{text}");
    // Every table cell has a paragraph.
    assert_eq!(document.matches("<w:tc>").count(), document.matches("<w:tc><w:tcPr>").count());
    for cell in document.split("<w:tc>").skip(1) {
        let cell = &cell[..cell.find("</w:tc>").unwrap()];
        assert!(cell.contains("<w:p>") || cell.contains("<w:p/>"), "cell without a paragraph");
    }
}

// --- PDF ---------------------------------------------------------------------------------

/// Text of an uncompressed PDF written by krilla: lines of text per page, decoded through
/// each font's ToUnicode CMap (and /ActualText spans).
fn pdf_text(pdf: &[u8]) -> Vec<Vec<String>> {
    let src = String::from_utf8_lossy(pdf);
    let mut objects: HashMap<u32, &str> = HashMap::new();
    let mut rest: &str = &src;
    while let Some(pos) = rest.find(" 0 obj") {
        let head = &rest[..pos];
        let start = head.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + 1);
        let number: u32 = head[start..].parse().unwrap_or(0);
        let body_start = pos + 6;
        let end = rest[body_start..].find("endobj").map_or(rest.len(), |e| body_start + e);
        objects.insert(number, &rest[body_start..end]);
        rest = &rest[end..];
    }
    let reference = |dict: &str, key: &str| -> Option<u32> {
        let at = dict.find(&format!("/{key} "))? + key.len() + 2;
        dict[at..].split(' ').next()?.parse().ok()
    };
    let stream = |number: u32| -> &str {
        let body = objects[&number];
        let start = body.find("stream").unwrap() + 6;
        let end = body.rfind("endstream").unwrap();
        body[start..end].trim_matches(['\r', '\n'])
    };
    let hex = |s: &str| u32::from_str_radix(s, 16).unwrap();
    let utf16 = |s: &str| -> String {
        let units: Vec<u16> = (0..s.len() / 4).map(|i| hex(&s[i * 4..i * 4 + 4]) as u16).collect();
        char::decode_utf16(units).map(|c| c.unwrap_or('\u{FFFD}')).collect()
    };
    let cmap = |number: u32| -> HashMap<u32, String> {
        let text = stream(number);
        let mut map = HashMap::new();
        for section in text.split("beginbfchar").skip(1) {
            let section = &section[..section.find("endbfchar").unwrap()];
            let tokens: Vec<&str> = section.split(['<', '>']).map(str::trim).filter(|t| !t.is_empty()).collect();
            for pair in tokens.chunks(2) {
                map.insert(hex(pair[0]), utf16(pair[1]));
            }
        }
        for section in text.split("beginbfrange").skip(1) {
            let section = &section[..section.find("endbfrange").unwrap()];
            for line in section.lines().filter(|l| !l.trim().is_empty()) {
                let tokens: Vec<&str> = line.split(['<', '>', '[', ']']).map(str::trim).filter(|t| !t.is_empty()).collect();
                let (lo, hi) = (hex(tokens[0]), hex(tokens[1]));
                for (k, code) in (lo..=hi).enumerate() {
                    let target = if tokens.len() > 3 {
                        utf16(tokens[2 + k])
                    } else {
                        let base: Vec<char> = utf16(tokens[2]).chars().collect();
                        let last = base.last().map_or(0, |&c| c as u32) + k as u32;
                        base[..base.len() - 1].iter().chain(char::from_u32(last).as_ref()).collect()
                    };
                    map.insert(code, target);
                }
            }
        }
        map
    };

    let mut pages = Vec::new();
    for page in objects.values().filter(|o| o.contains("/Type/Page/") || o.contains("/Type/Page>")) {
        let resources = objects[&reference(page, "Resources").expect("resources")];
        let fonts_at = resources.find("/Font<<").expect("font resources") + 7;
        let font_dict = &resources[fonts_at..fonts_at + resources[fonts_at..].find(">>").unwrap()];
        let mut fonts: HashMap<String, HashMap<u32, String>> = HashMap::new();
        for entry in font_dict.split('/').skip(1) {
            let mut parts = entry.split_whitespace();
            let (name, number) = (parts.next().unwrap(), parts.next().unwrap().parse::<u32>().unwrap());
            if let Some(to_unicode) = reference(objects[&number], "ToUnicode") {
                fonts.insert(name.to_owned(), cmap(to_unicode));
            }
        }
        let content = stream(reference(page, "Contents").expect("contents")).as_bytes();
        let y_of_tm = |operands: &[String]| operands.last().and_then(|y| y.parse::<f32>().ok());
        let mut lines: Vec<(f32, String)> = Vec::new();
        let mut font: Option<&HashMap<u32, String>> = None;
        let mut operands: Vec<String> = Vec::new();
        let mut strings: Vec<Vec<u8>> = Vec::new();
        let mut actual: Option<String> = None;
        let mut spans: Vec<bool> = Vec::new();
        let mut i = 0;
        while i < content.len() {
            let c = content[i];
            match c {
                b'(' => {
                    let mut depth = 1;
                    let mut bytes = Vec::new();
                    i += 1;
                    while i < content.len() && depth > 0 {
                        match content[i] {
                            b'\\' => {
                                i += 1;
                                match content[i] {
                                    b'0'..=b'7' => {
                                        let mut value = 0u32;
                                        let mut n = 0;
                                        while n < 3 && i < content.len() && (b'0'..=b'7').contains(&content[i]) {
                                            value = value * 8 + u32::from(content[i] - b'0');
                                            i += 1;
                                            n += 1;
                                        }
                                        bytes.push(value as u8);
                                        continue;
                                    }
                                    b'n' => bytes.push(b'\n'),
                                    b'r' => bytes.push(b'\r'),
                                    b't' => bytes.push(b'\t'),
                                    b'b' => bytes.push(8),
                                    b'f' => bytes.push(12),
                                    other => bytes.push(other),
                                }
                            }
                            b'(' => {
                                depth += 1;
                                bytes.push(b'(');
                            }
                            b')' => {
                                depth -= 1;
                                if depth > 0 {
                                    bytes.push(b')');
                                }
                            }
                            other => bytes.push(other),
                        }
                        i += 1;
                    }
                    strings.push(bytes);
                    continue;
                }
                b'<' if content.get(i + 1) == Some(&b'<') => i += 2,
                b'>' if content.get(i + 1) == Some(&b'>') => i += 2,
                b'<' => {
                    let end = i + content[i..].iter().position(|&b| b == b'>').unwrap();
                    let digits: String = String::from_utf8_lossy(&content[i + 1..end]).split_whitespace().collect();
                    strings.push((0..digits.len() / 2).map(|k| hex(&digits[k * 2..k * 2 + 2]) as u8).collect());
                    i = end + 1;
                }
                b'[' | b']' => i += 1,
                b'/' => {
                    let end = i + 1 + content[i + 1..].iter().position(|b| b" \n\r\t/[]()<>".contains(b)).unwrap_or(content.len() - i - 1);
                    let name = String::from_utf8_lossy(&content[i..end]).into_owned();
                    if name == "/ActualText" {
                        actual = Some(String::new());
                    }
                    operands.push(name);
                    i = end;
                }
                c if c.is_ascii_whitespace() => i += 1,
                _ => {
                    let end = i + content[i..].iter().position(|b| b" \n\r\t/[]()<>".contains(b)).unwrap_or(content.len() - i);
                    let token = String::from_utf8_lossy(&content[i..end]).into_owned();
                    i = end;
                    if token.parse::<f32>().is_ok() {
                        operands.push(token);
                        continue;
                    }
                    match token.as_str() {
                        "Tf" => font = fonts.get(operands[operands.len() - 2].trim_start_matches('/')),
                        "Tm" => {
                            let y = y_of_tm(&operands).unwrap();
                            if lines.last().is_none_or(|(last, _)| (last - y).abs() > 0.5) {
                                lines.push((y, String::new()));
                            }
                        }
                        "BDC" => {
                            let text = actual.take().map(|_| {
                                let bytes = strings.pop().unwrap_or_default();
                                let units: Vec<u16> = bytes.chunks(2).skip(1).map(|p| u16::from_be_bytes([p[0], *p.get(1).unwrap_or(&0)])).collect();
                                String::from_utf16_lossy(&units)
                            });
                            if let (Some(text), Some((_, line))) = (&text, lines.last_mut()) {
                                line.push_str(text);
                            }
                            spans.push(text.is_some());
                        }
                        "BMC" => spans.push(false),
                        "EMC" => {
                            spans.pop();
                        }
                        "TJ" | "Tj" => {
                            if !spans.iter().any(|&s| s)
                                && let (Some(map), Some((_, line))) = (font, lines.last_mut())
                            {
                                for bytes in &strings {
                                    for pair in bytes.chunks(2) {
                                        let code = u32::from(pair[0]) << 8 | u32::from(*pair.get(1).unwrap_or(&0));
                                        line.push_str(map.get(&code).map_or("\u{FFFD}", String::as_str));
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                    operands.clear();
                    strings.clear();
                }
            }
        }
        pages.push(lines.into_iter().map(|(_, l)| l).collect());
    }
    pages
}

fn pdf_uncompressed(markdown: &str, meta: &DocMeta) -> Vec<u8> {
    let (title, blocks) = markdown::take_title(markdown::parse(markdown, true), &meta.title);
    pdf::render(&title, &blocks, meta, false).unwrap()
}

fn page_lines(markdown: &str, meta: &DocMeta) -> Vec<Vec<String>> {
    let (title, blocks) = markdown::take_title(markdown::parse(markdown, true), &meta.title);
    pdf::page_lines(&title, &blocks, meta)
}

/// `pdftotext` output, if poppler is installed (it is not needed for the tests to pass).
fn pdftotext(pdf: &[u8]) -> Option<String> {
    let path = std::env::temp_dir().join(format!("waxseal-export-test-{}-{:?}.pdf", std::process::id(), std::thread::current().id()));
    std::fs::write(&path, pdf).ok()?;
    // Ask for UTF-8: Windows builds of pdftotext otherwise write the system's legacy code page.
    let output = std::process::Command::new("pdftotext").args(["-enc", "UTF-8"]).arg(&path).arg("-").output();
    let _ = std::fs::remove_file(&path);
    let output = output.ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn page_count(pdf: &[u8]) -> usize {
    let text = String::from_utf8_lossy(pdf);
    text.matches("/Type/Page/").count() + text.matches("/Type/Page>").count()
}

#[test]
fn pdf_text_round_trips() {
    let pages = pdf_text(&pdf_uncompressed(SAMPLE, &meta()));
    assert_eq!(pages.len(), 1);
    let lines = &pages[0];
    for expected in [
        "PRIVILEGED & CONFIDENTIAL — ATTORNEY WORK PRODUCT",
        "Rivera — contract dispute intake",
        "Tue 2 Dec 2026 · 47 min · Me, Ms. Rivera",
        "Summary",
        "Ms. Rivera described the timeline of the dispute…",
        "\u{2022}The contract was signed on 3 March 2026 (Ms. Rivera).",
        "Send engagement letter — Me (Friday)",
        "Request the signed contract — Ms. Rivera",
        "[00:04] Ms. Rivera: Of course. Let me start with the timeline.",
        // Footer text and folio share a baseline.
        "Exported from Waxsealpage 1 of 1",
    ] {
        assert!(lines.iter().any(|l| l == expected), "missing line {expected:?} in {lines:#?}");
    }
    let compressed = to_pdf(SAMPLE, &meta()).unwrap();
    if let Some(text) = pdftotext(&compressed) {
        assert!(text.contains("Send engagement letter — Me (Friday)") && text.contains("page 1 of 1"), "{text}");
    }
}

#[test]
fn pdf_is_well_formed_with_embedded_subset_fonts() {
    let pdf = to_pdf(SAMPLE, &meta()).unwrap();
    assert!(pdf.starts_with(b"%PDF-1.7"));
    assert!(pdf.trim_ascii_end().ends_with(b"%%EOF"));
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(page_count(&pdf), 1);
    assert!(text.contains("/MediaBox[0 0 612 792]"), "US Letter");
    // Subset (tagged "ABCDEF+") TrueType fonts with their programs embedded.
    let fonts: BTreeSet<&str> = text.match_indices("/BaseFont/").map(|(i, _)| text[i + 10..].split(['/', ' ', '>']).next().unwrap()).collect();
    assert!(fonts.iter().any(|f| f.ends_with("+Newsreader16pt-Regular")), "{fonts:?}");
    assert!(fonts.iter().any(|f| f.ends_with("+Inter-SemiBold")), "{fonts:?}");
    assert!(fonts.iter().all(|f| f.as_bytes().get(6) == Some(&b'+')), "subset tags: {fonts:?}");
    assert_eq!(text.matches("/FontFile2 ").count(), text.matches("/Subtype/Type0").count());
    assert!(text.contains("/Outlines"), "headings outline");
    let uncompressed = String::from_utf8_lossy(&pdf_uncompressed(SAMPLE, &meta())).into_owned();
    assert!(uncompressed.contains("/Title(Rivera") || uncompressed.contains("/Title<FEFF"), "title metadata");
    assert!(uncompressed.contains("/Creator(Waxseal)"));
}

#[test]
fn pdf_lays_out_every_construct() {
    let pages = page_lines(KITCHEN_SINK, &meta());
    let all: Vec<&String> = pages.iter().flatten().collect();
    let has = |s: &str| all.iter().any(|l| l.contains(s));
    for expected in [
        "Kitchen sink",
        "Intro with bold, italic, both, code, struck and a link (https://example.com/a?b=1&c=2).",
        "Line one",
        "line two after a hard break.",
        "A third-level heading",
        "1.",
        "nested bullet",
        "open task",
        "A quoted remark.",
        "a list in a quote",
        "let x = 1;   // code keeps its spacing",
        "Name",
        "Hours",
        "Opposing counsel",
        "0.25",
        "<div>raw html</div>",
        "a diagram",
    ] {
        assert!(has(expected), "missing {expected:?} in {all:#?}");
    }
    let pdf = to_pdf(KITCHEN_SINK, &meta()).unwrap();
    assert!(String::from_utf8_lossy(&pdf).contains("/URI(https://example.com/a?b=1&c=2)"), "clickable link");
}

#[test]
fn pdf_breaks_long_words_urls_and_cjk() {
    let long_word = "Supercalifragilistic".repeat(40);
    let url = format!("https://example.com/{}", "segment".repeat(60));
    let cjk = "会議の記録".repeat(80);
    let md = format!("{long_word}\n\nSee [the file]({url}).\n\n{cjk}\n\n`{}`", "x".repeat(500));
    let pages = page_lines(&md, &DocMeta::default());
    let lines: Vec<&String> = pages.iter().flatten().collect();
    let joined: String = lines.iter().map(|l| l.as_str()).collect();
    for part in [long_word.as_str(), url.as_str(), cjk.as_str()] {
        assert!(joined.contains(part), "text lost while breaking");
    }
    assert!(lines.len() > 12, "long words were broken over several lines");
    // Every line fits: compare against the widest possible line of 'M's.
    for line in &lines {
        assert!(line.chars().count() < 160, "suspiciously long line: {line}");
    }
}

#[test]
fn pdf_long_transcript_paginates_quickly() {
    let md = long_transcript(30_000);
    let started = Instant::now();
    let pdf = to_pdf(&md, &meta()).unwrap();
    let pdf_time = started.elapsed();
    let started = Instant::now();
    let docx = to_docx(&md, &meta()).unwrap();
    let docx_time = started.elapsed();
    let started = Instant::now();
    let html = to_html(&md, &meta());
    let text = to_plain_text(&md);
    let rest_time = started.elapsed();
    eprintln!("30,000 words: PDF {pdf_time:?} ({} KB), DOCX {docx_time:?} ({} KB), HTML+text {rest_time:?}", pdf.len() / 1024, docx.len() / 1024);
    assert!(html.len() > 150_000 && text.len() > 150_000);
    let pages = page_count(&pdf);
    assert!(pages > 20, "{pages} pages");
    assert!(String::from_utf8_lossy(&pdf).contains("/FontFile2 "));
    assert_valid_docx(&docx);
    // Generous bound: debug builds on slow CI machines; the release build is far faster.
    assert!(pdf_time.as_secs() < 30 && docx_time.as_secs() < 30, "too slow: {pdf_time:?} / {docx_time:?}");

    // Layout invariants: every page but the last is reasonably full, no page ends with a
    // heading, and no paragraph leaves a single line behind.
    let laid_out = page_lines(&md, &meta());
    assert_eq!(laid_out.len(), pages);
    for (i, page) in laid_out.iter().enumerate().take(laid_out.len() - 1) {
        // Page one also holds the title block and five section headings.
        let minimum = if i == 0 { 20 } else { 32 };
        assert!(page.len() >= minimum, "page {} has only {} lines", i + 1, page.len());
        let last = page.last().unwrap();
        assert!(!["Summary", "Facts as stated", "Action items", "Transcript", "Full transcript"].contains(&last.as_str()), "page ends with heading {last}");
    }
    let total_words: usize = laid_out.iter().flatten().map(|l| l.split_whitespace().count()).sum();
    assert!(total_words >= 30_000, "{total_words} words laid out");
}

#[test]
fn pdf_one_huge_paragraph() {
    // A transcript pasted as a single paragraph: lines must still be found in linear time.
    let md = long_transcript(30_000).replace("\n\n", " ");
    let started = Instant::now();
    let pdf = to_pdf(&md, &DocMeta::default()).unwrap();
    let elapsed = started.elapsed();
    eprintln!("one 30,000-word paragraph: PDF {elapsed:?}, {} pages", page_count(&pdf));
    assert!(page_count(&pdf) > 40);
    assert!(elapsed.as_secs() < 30, "too slow: {elapsed:?}");
}

#[test]
fn pdf_repeats_table_headers_across_pages() {
    let mut md = String::from("| Time | Speaker | Note |\n|---|---|---|\n");
    for i in 0..120 {
        md.push_str(&format!("| 00:{i:02} | Ms. Rivera | Point number {i} about the delivery schedule |\n"));
    }
    let pages = page_lines(&md, &DocMeta::default());
    assert!(pages.len() >= 3, "{} pages", pages.len());
    for page in &pages {
        assert_eq!(page.first().map(String::as_str), Some("Time"), "header row first on every page: {page:?}");
    }
    let body: Vec<&String> = pages.iter().flatten().filter(|l| l.starts_with("Point number")).collect();
    assert_eq!(body.len(), 120);
}

// --- every format ------------------------------------------------------------------------

fn all_formats(md: &str, meta: &DocMeta) -> (Vec<u8>, HashMap<String, String>, String, String) {
    let pdf = to_pdf(md, meta).unwrap();
    assert!(pdf.starts_with(b"%PDF-") && pdf.trim_ascii_end().ends_with(b"%%EOF"));
    let docx = assert_valid_docx(&to_docx(md, meta).unwrap());
    (pdf, docx, to_html(md, meta), to_plain_text(md))
}

#[test]
fn cjk_arabic_hebrew_and_emoji() {
    let md = "## 会议记录\n\n田中さんは、契約は三月三日に署名されたと述べた。한국어 문장도 있습니다。\n\n\
              ## ملخص\n\nقالت السيدة ريفيرا إن العقد وُقّع في ٣ مارس ٢٠٢٦، وإن التسليم تأخر ستة أسابيع.\n\n\
              שלום עולם — Hebrew with English inside.\n\n\
              - [ ] 送信 the letter 📨 by Friday ✅\n- Emoji family 👨‍👩‍👧 and flag 🇯🇵 and ❤️\n\n\
              | 名前 | الدور |\n|---|---|\n| 陈 | عميل |";
    let meta = DocMeta { title: "多言語 — متعدد اللغات".into(), ..meta() };
    let (pdf, docx, html, text) = all_formats(md, &meta);
    assert!(page_count(&pdf) >= 1);
    let document = &docx["word/document.xml"];
    assert!(document.contains("<w:bidi/>") && document.contains("<w:rtl/>"), "RTL paragraphs and runs");
    assert!(docx_text(document).contains("قالت السيدة ريفيرا"));
    assert!(html.contains("dir=\"rtl\"") && html.contains("👨‍👩‍👧"));
    assert!(text.contains("[ ] 送信 the letter 📨 by Friday ✅"));

    // Text survives layout in logical order per run; RTL runs are reversed visually.
    let lines = page_lines(md, &meta);
    let joined: String = lines.iter().flatten().map(String::as_str).collect();
    assert!(joined.contains("田中さんは、契約は三月三日に署名されたと述べた。"), "{joined}");
    assert!(joined.contains("📨") && joined.contains("👨\u{200d}👩\u{200d}👧"), "{joined}");
    if let Some(extracted) = pdftotext(&pdf) {
        assert!(extracted.contains("会议记录") && extracted.contains("送信"), "{extracted}");
    }
}

#[test]
fn empty_and_blank_documents() {
    for md in ["", "   \n\n  ", "<!-- only a comment -->"] {
        let (pdf, docx, html, text) = all_formats(md, &DocMeta::default());
        assert_eq!(page_count(&pdf), 1);
        assert!(docx["word/document.xml"].contains("<w:body><w:p/><w:sectPr>"), "{}", docx["word/document.xml"]);
        assert!(!docx.contains_key("word/header1.xml"));
        assert_eq!(
            html,
            "<meta charset=\"utf-8\"><div style=\"font-family:Newsreader,Georgia,'Times New Roman',serif;font-size:11pt;line-height:1.45;color:#1D1A16\"></div>"
        );
        assert_eq!(text, "");
    }
    // Metadata alone still makes a document.
    let pages = pdf_text(&pdf_uncompressed("", &meta()));
    assert!(pages[0].iter().any(|l| l == "Rivera — contract dispute intake"));
}

#[test]
fn hostile_input_never_panics() {
    let nested_lists: String = (0..60).map(|i| format!("{}{} item\n", "  ".repeat(i), if i % 2 == 0 { "-" } else { "1." })).collect();
    let cases = [
        format!("{}x", ">".repeat(20_000)),
        format!("{}x{}", "*".repeat(5000), "_".repeat(5000)),
        format!("{}x", "[".repeat(5000)),
        nested_lists,
        "| a |\n|---|---|---|\n| 1 | 2 | 3 | 4 |\n| only |\n".into(),
        "\u{0}\u{1}\u{7f}\u{85}\u{2028}\u{2029}\u{200b}\u{feff}\u{202e}reversed\u{202c} text\r\nline\rline".into(),
        "- [ ]\n- [x]\n-\n1.\n\n#\n\n##\n\n> \n\n```\n".into(),
        "a\u{301}\u{302}\u{303}".repeat(400),
        "\u{fffd}\u{fffe}\u{ffff}\u{10ffff} \u{e000}".into(),
        "\t\tindented with tabs\n\n    code\twith\ttabs".into(),
        "[link]( javascript:alert(1) ) [empty]() <javascript:alert(1)> <mailto:a@b.c>".into(),
    ];
    for md in &cases {
        let meta = DocMeta { title: md.chars().take(200).collect(), ..meta() };
        all_formats(md, &meta);
    }
}

/// Writes sample exports for a visual check: `WAXSEAL_EXPORT_SAMPLES=<dir> cargo test -p
/// waxseal-core write_samples -- --ignored` (optionally `WAXSEAL_EXPORT_MARKDOWN=<file>`).
#[test]
#[ignore = "writes sample files"]
fn write_samples() {
    let dir = std::env::var_os("WAXSEAL_EXPORT_SAMPLES").map(std::path::PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("waxseal-export-samples"));
    std::fs::create_dir_all(&dir).unwrap();
    let markdown = match std::env::var("WAXSEAL_EXPORT_MARKDOWN") {
        Ok(path) => std::fs::read_to_string(path).unwrap(),
        Err(_) => format!("{SAMPLE}\n{}", &long_transcript(1500)[SAMPLE.len()..]),
    };
    std::fs::write(dir.join("sample.pdf"), to_pdf(&markdown, &meta()).unwrap()).unwrap();
    std::fs::write(dir.join("sample.docx"), to_docx(&markdown, &meta()).unwrap()).unwrap();
    std::fs::write(dir.join("sample.html"), to_html(&markdown, &meta())).unwrap();
    std::fs::write(dir.join("sample.txt"), to_plain_text(&markdown)).unwrap();
    std::fs::write(dir.join("kitchen-sink.pdf"), to_pdf(KITCHEN_SINK, &meta()).unwrap()).unwrap();
    std::fs::write(dir.join("kitchen-sink.docx"), to_docx(KITCHEN_SINK, &meta()).unwrap()).unwrap();
    eprintln!("wrote samples to {}", dir.display());
}
