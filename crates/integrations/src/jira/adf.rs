//! Atlassian Document Format (ADF), the JSON tree of descriptions and comments in Jira v3:
//! read as plain text here, written from Markdown in `markdown`.

mod markdown;

pub use markdown::text_to_adf;

use serde_json::Value;

/// Turns an ADF tree into text. Unknown nodes are traversed, their text is
/// kept. `null` or another type yields an empty text; a plain string
/// (older API) is taken over unchanged.
pub fn adf_to_text(value: &Value) -> String {
    if let Some(s) = value.as_str() {
        return s.to_string();
    }
    let mut out = String::new();
    node(value, &mut out);
    out.trim().to_string()
}

/// Like [`adf_to_text`]; mentions of `me` (account ID) appear as `@Du`.
pub fn adf_to_text_for(value: &Value, me: &str) -> String {
    fn replace(n: &mut Value, me: &str) {
        if n["type"] == "mention" && n["attrs"]["id"] == me {
            n["attrs"]["text"] = Value::String(format!("@{}", cockpit_core::ME_MARK));
        }
        if let Some(children) = n["content"].as_array_mut() {
            for k in children {
                replace(k, me);
            }
        }
    }
    let mut copy = value.clone();
    replace(&mut copy, me);
    adf_to_text(&copy)
}

fn children(n: &Value, out: &mut String) {
    for k in n["content"].as_array().into_iter().flatten() {
        node(k, out);
    }
}

fn line_end(out: &mut String) {
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
}

fn node(n: &Value, out: &mut String) {
    match n["type"].as_str().unwrap_or("") {
        "text" => out.push_str(n["text"].as_str().unwrap_or("")),
        "hardBreak" => out.push('\n'),
        "mention" | "emoji" => out.push_str(n["attrs"]["text"].as_str().unwrap_or("")),
        "inlineCard" => out.push_str(n["attrs"]["url"].as_str().unwrap_or("")),
        "bulletList" | "orderedList" => {
            line_end(out);
            let numbered = n["type"] == "orderedList";
            for (i, entry) in n["content"].as_array().into_iter().flatten().enumerate() {
                let mut line = String::new();
                children(entry, &mut line);
                if numbered {
                    out.push_str(&format!("{}. ", i + 1));
                } else {
                    out.push_str("• ");
                }
                out.push_str(line.trim_end());
                out.push('\n');
            }
        }
        "paragraph" | "heading" | "codeBlock" | "blockquote" | "rule" => {
            line_end(out);
            children(n, out);
            line_end(out);
        }
        _ => children(n, out),
    }
}

#[cfg(test)]
mod tests;
