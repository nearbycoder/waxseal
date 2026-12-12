//! GBNF grammars (llama.cpp's grammar format) for the JSON shapes the notes model must produce.
//! Constraining decoding to the grammar makes even small models emit parseable JSON with
//! exactly the keys we ask for, in order.

use std::fmt::Write as _;

/// A JSON shape.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Str,
    /// An array of strings with at most `max` items.
    StrList {
        max: u32,
    },
    /// An object with these keys, in this order, all required.
    Obj(Vec<(String, Shape)>),
    /// An array of objects with at most `max` items.
    List {
        item: Box<Shape>,
        max: u32,
    },
}

struct Gen {
    rules: String,
    next: usize,
}

fn write_lit(out: &mut String, s: &str) {
    // A GBNF string literal containing a JSON string literal, e.g. "\"summary\"".
    let json = serde_json::to_string(s).expect("string");
    out.push('"');
    for c in json.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
}

impl Gen {
    fn alloc_rule(&mut self) -> usize {
        let id = self.next;
        self.next += 1;
        id
    }

    fn shape(&mut self, s: &Shape) -> String {
        match s {
            Shape::Str => "string".into(),
            Shape::StrList { max } => {
                let id = self.alloc_rule();
                let _ = writeln!(self.rules, "r{id} ::= \"[\" ws ( string ( \",\" ws string ){{0,{}}} )? \"]\" ws", max.saturating_sub(1));
                format!("r{id}")
            }
            Shape::Obj(fields) => {
                let values: Vec<String> = fields.iter().map(|(_, shape)| self.shape(shape)).collect();
                let id = self.alloc_rule();
                let _ = write!(self.rules, "r{id} ::= \"{{\" ws");
                for (i, ((key, _), value)) in fields.iter().zip(values).enumerate() {
                    if i > 0 {
                        self.rules.push_str(" \",\" ws");
                    }
                    self.rules.push(' ');
                    write_lit(&mut self.rules, key);
                    let _ = write!(self.rules, " ws \":\" ws {value}");
                }
                self.rules.push_str(" \"}\" ws\n");
                format!("r{id}")
            }
            Shape::List { item, max } => {
                let item = self.shape(item);
                let id = self.alloc_rule();
                let _ = writeln!(self.rules, "r{id} ::= \"[\" ws ( {item} ( \",\" ws {item} ){{0,{}}} )? \"]\" ws", max.saturating_sub(1));
                format!("r{id}")
            }
        }
    }
}

/// The grammar whose root is `shape`.
pub fn grammar(shape: &Shape) -> String {
    let mut g = Gen { rules: String::with_capacity(512), next: 0 };
    let root = g.shape(shape);
    let mut out = String::with_capacity(g.rules.len() + 160);
    let _ = writeln!(out, "root ::= {root}");
    out.push_str(&g.rules);
    // JSON strings: no raw control characters; standard escapes. Whitespace is bounded so a
    // model can't loop on newlines.
    out.push_str(r#"string ::= "\"" ( [^"\\\x7F\x00-\x1F] | "\\" ( ["\\/bfnrt] | "u" [0-9a-fA-F]{4} ) )* "\"" ws"#);
    out.push('\n');
    out.push_str("ws ::= [ \\t\\n]{0,4}\n");
    out
}

/// Byte offset of the opening `"` matching the closing `"` at `s.len() - 1`, skipping escaped quotes.
fn find_opening_quote(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    if bytes.last() != Some(&b'"') || bytes.len() < 2 {
        return None;
    }
    let mut i = bytes.len() - 1;
    while i > 0 {
        i -= 1;
        if bytes[i] == b'"' {
            // Count consecutive backslashes immediately before bytes[i].
            let mut slashes = 0usize;
            let mut k = i;
            while k > 0 && bytes[k - 1] == b'\\' {
                slashes += 1;
                k -= 1;
            }
            if slashes.is_multiple_of(2) {
                return Some(i);
            }
        }
    }
    None
}

/// Closes a JSON document cut off mid-way (the model hit its token limit): finishes an open
/// string (stripping incomplete escapes), drops a dangling key or comma, and closes open arrays
/// and objects.
pub fn repair_json(text: &str) -> String {
    let start = text.find('{').unwrap_or(0);
    let s = &text[start..];
    let mut stack: Vec<char> = Vec::new();
    let mut in_str = false;
    let mut escaped = false;
    for c in s.chars() {
        if in_str {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '{' => stack.push('}'),
            '[' => stack.push(']'),
            '}' | ']' => {
                stack.pop();
            }
            _ => {}
        }
    }
    let mut out = String::with_capacity(s.len() + stack.len() + 2);
    out.push_str(s);
    if in_str {
        if escaped {
            out.pop();
        } else {
            // Strip an incomplete `\u`, `\u0`, `\u00`, or `\u00A` escape if unescaped.
            let tail_hex = out.bytes().rev().take(3).take_while(u8::is_ascii_hexdigit).count();
            let u_pos = out.len().saturating_sub(tail_hex + 2);
            if out.len() >= tail_hex + 2 && &out.as_bytes()[u_pos..u_pos + 2] == b"\\u" {
                let mut slashes = 0usize;
                let mut k = u_pos;
                while k > 0 && out.as_bytes()[k - 1] == b'\\' {
                    slashes += 1;
                    k -= 1;
                }
                if slashes.is_multiple_of(2) {
                    out.truncate(u_pos);
                }
            }
        }
        out.push('"');
    }
    // Trim a dangling `,`, `"key":`, or bare `"key"` inside an object before closing.
    loop {
        out.truncate(out.trim_end().len());
        if out.ends_with(',') {
            out.pop();
            continue;
        }
        if out.ends_with(':') {
            out.pop();
            out.truncate(out.trim_end().len());
            if let Some(q) = find_opening_quote(&out) {
                out.truncate(q);
            }
            continue;
        }
        if stack.last() == Some(&'}')
            && out.ends_with('"')
            && let Some(q) = find_opening_quote(&out)
        {
            let before = out[..q].trim_end();
            if before.ends_with(',') || before.ends_with('{') {
                out.truncate(q);
                continue;
            }
        }
        break;
    }
    while let Some(c) = stack.pop() {
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_object_grammar() {
        let g = grammar(&Shape::Obj(vec![
            ("summary".into(), Shape::Str),
            ("decisions".into(), Shape::StrList { max: 12 }),
            ("action_items".into(), Shape::List { item: Box::new(Shape::Obj(vec![("task".into(), Shape::Str), ("owner".into(), Shape::Str)])), max: 20 }),
        ]));
        assert!(g.starts_with("root ::= r"));
        assert!(g.contains(r#""\"summary\"" ws ":" ws string"#), "{g}");
        assert!(g.contains("{0,11}"));
        assert!(g.contains("{0,19}"));
        assert!(g.contains("string ::="));
    }

    #[test]
    fn repairs_truncated_json() {
        let cut = r#"{"summary": "The client described", "decisions": ["Sign by Fri"#;
        let fixed = repair_json(cut);
        let v: serde_json::Value = serde_json::from_str(&fixed).unwrap();
        assert_eq!(v["decisions"][0], "Sign by Fri");
        let cut = r#"{"summary": "x", "decisions": ["a"], "#;
        assert!(serde_json::from_str::<serde_json::Value>(&repair_json(cut)).is_ok());
        let cut = r#"{"summary": "x", "follow_ups":"#;
        assert!(serde_json::from_str::<serde_json::Value>(&repair_json(cut)).is_ok());
        let cut = "noise before {\"a\": \"b\\";
        assert!(serde_json::from_str::<serde_json::Value>(&repair_json(cut)).is_ok());
        let cut = r#"{"a": "b\u00"#;
        let v: serde_json::Value = serde_json::from_str(&repair_json(cut)).unwrap();
        assert_eq!(v["a"], "b");
        let cut = r#"{"a": "x", "dangling_ke"#;
        let v: serde_json::Value = serde_json::from_str(&repair_json(cut)).unwrap();
        assert_eq!(v["a"], "x");
    }
}
