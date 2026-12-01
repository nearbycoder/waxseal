//! GBNF grammars (llama.cpp's grammar format) for the JSON shapes the notes model must produce.
//! Constraining decoding to the grammar makes even small models emit parseable JSON with
//! exactly the keys we ask for, in order.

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
    rules: Vec<String>,
    next: usize,
}

fn lit(s: &str) -> String {
    // A GBNF string literal containing a JSON string literal, e.g. "\"summary\"".
    let json = serde_json::to_string(s).expect("string");
    let mut out = String::from("\"");
    for c in json.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Gen {
    fn rule(&mut self, body: String) -> String {
        let name = format!("r{}", self.next);
        self.next += 1;
        self.rules.push(format!("{name} ::= {body}"));
        name
    }

    fn shape(&mut self, s: &Shape) -> String {
        match s {
            Shape::Str => "string".into(),
            Shape::StrList { max } => {
                let body = format!("\"[\" ws ( string ( \",\" ws string ){{0,{}}} )? \"]\" ws", max.saturating_sub(1));
                self.rule(body)
            }
            Shape::Obj(fields) => {
                let mut parts = vec!["\"{\" ws".to_owned()];
                for (i, (key, shape)) in fields.iter().enumerate() {
                    let value = self.shape(shape);
                    if i > 0 {
                        parts.push("\",\" ws".into());
                    }
                    parts.push(format!("{} ws \":\" ws {}", lit(key), value));
                }
                parts.push("\"}\" ws".into());
                self.rule(parts.join(" "))
            }
            Shape::List { item, max } => {
                let item = self.shape(item);
                let body = format!("\"[\" ws ( {item} ( \",\" ws {item} ){{0,{}}} )? \"]\" ws", max.saturating_sub(1));
                self.rule(body)
            }
        }
    }
}

/// The grammar whose root is `shape`.
pub fn grammar(shape: &Shape) -> String {
    let mut g = Gen { rules: Vec::new(), next: 0 };
    let root = g.shape(shape);
    let mut out = format!("root ::= {root}\n");
    for r in &g.rules {
        out.push_str(r);
        out.push('\n');
    }
    // JSON strings: no raw control characters; standard escapes. Whitespace is bounded so a
    // model can't loop on newlines.
    out.push_str(r#"string ::= "\"" ( [^"\\\x7F\x00-\x1F] | "\\" ( ["\\/bfnrt] | "u" [0-9a-fA-F]{4} ) )* "\"" ws"#);
    out.push('\n');
    out.push_str("ws ::= [ \\t\\n]{0,4}\n");
    out
}

/// Closes a JSON document cut off mid-way (the model hit its token limit): finishes an open
/// string, drops a dangling key or comma, and closes open arrays and objects.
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
    let mut out = s.to_owned();
    if in_str {
        if escaped {
            out.pop();
        }
        out.push('"');
    }
    // Trim a dangling `,` or `"key":` before closing.
    loop {
        let trimmed = out.trim_end().to_owned();
        if trimmed.ends_with(',') || trimmed.ends_with(':') {
            let cut = trimmed.len() - 1;
            out.truncate(cut);
            if out.trim_end().ends_with('"') && trimmed.ends_with(':') {
                // Drop the key string too.
                let t = out.trim_end().to_owned();
                if let Some(q) = t[..t.len() - 1].rfind('"') {
                    out.truncate(q);
                }
            }
            continue;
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
    }
}
