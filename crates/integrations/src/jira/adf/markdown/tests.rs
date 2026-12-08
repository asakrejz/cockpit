use super::*;

/// The blocks of the converted document.
fn blocks(text: &str) -> Value {
    let doc = text_to_adf(text);
    assert_eq!((&doc["type"], &doc["version"]), (&json!("doc"), &json!(1)));
    doc["content"].clone()
}

fn text(t: &str) -> Value {
    json!({"type": "text", "text": t})
}

fn marked(t: &str, marks: &[&str]) -> Value {
    let marks: Vec<Value> = marks.iter().map(|m| json!({"type": m})).collect();
    json!({"type": "text", "text": t, "marks": marks})
}

fn linked(t: &str, href: &str) -> Value {
    json!({"type": "text", "text": t, "marks": [{"type": "link", "attrs": {"href": href}}]})
}

fn p(content: &[Value]) -> Value {
    json!({"type": "paragraph", "content": content})
}

fn br() -> Value {
    json!({"type": "hardBreak"})
}

fn item(content: &[Value]) -> Value {
    json!({"type": "listItem", "content": content})
}

/// All text of the document, one line per `hardBreak` and block.
fn all_text(value: &Value, out: &mut String) {
    if let Some(t) = value["text"].as_str() {
        out.push_str(t);
    }
    if let Some(href) = value["marks"][0]["attrs"]["href"].as_str() {
        out.push(' ');
        out.push_str(href);
    }
    if let Some(language) = value["attrs"]["language"].as_str() {
        out.push_str(language);
        out.push('\n');
    }
    for child in value["content"].as_array().into_iter().flatten() {
        all_text(child, out);
    }
    if value["type"] != "text" {
        out.push('\n');
    }
}

#[test]
fn lines_form_a_paragraph_and_a_blank_line_ends_it() {
    assert_eq!(
        blocks("One\nTwo\n\n\nThree"),
        json!([p(&[text("One"), br(), text("Two")]), p(&[text("Three")])])
    );
    assert_eq!(
        blocks("One\r\nTwo"),
        json!([p(&[text("One"), br(), text("Two")])])
    );
    // Two spaces or a backslash at the end of a line are one break, not two.
    assert_eq!(
        blocks("One  \nTwo\\\nThree"),
        json!([p(&[text("One"), br(), text("Two"), br(), text("Three")])])
    );
}

#[test]
fn empty_text_is_an_empty_document() {
    assert_eq!(blocks(""), json!([]));
    assert_eq!(blocks("  \n\n "), json!([]));
}

#[test]
fn characters_that_only_look_like_markdown_stay_in_one_text() {
    for line in [
        "snake_case_name and a * b * c",
        "Costs 5 < 6 & 7 > 2 [sic]",
        "#42 is no heading, C# neither",
    ] {
        assert_eq!(blocks(line), json!([p(&[text(line)])]), "{line}");
    }
}

#[test]
fn headings_have_their_level() {
    for level in 1..=6 {
        assert_eq!(
            blocks(&format!("{} Title", "#".repeat(level))),
            json!([{"type": "heading", "attrs": {"level": level}, "content": [text("Title")]}])
        );
    }
    // Without text there is nothing to be a heading.
    assert_eq!(blocks("##"), json!([p(&[text("##")])]));
}

#[test]
fn bullet_and_ordered_lists_with_nesting() {
    assert_eq!(
        blocks("Intro\n- one\n- two\n  - inner\n"),
        json!([
            p(&[text("Intro")]),
            {"type": "bulletList", "content": [
                item(&[p(&[text("one")])]),
                item(&[
                    p(&[text("two")]),
                    json!({"type": "bulletList", "content": [item(&[p(&[text("inner")])])]}),
                ]),
            ]},
        ])
    );
    assert_eq!(
        blocks("1. a\n2. b"),
        json!([{"type": "orderedList", "content": [
            item(&[p(&[text("a")])]),
            item(&[p(&[text("b")])]),
        ]}])
    );
    assert_eq!(
        blocks("3. c")[0]["attrs"],
        json!({"order": 3}),
        "a list keeps its first number"
    );
    // A loose item keeps its paragraphs.
    assert_eq!(
        blocks("- a\n\n  more\n\n- b")[0]["content"][0],
        item(&[p(&[text("a")]), p(&[text("more")])])
    );
}

#[test]
fn list_items_hold_only_what_adf_allows_there() {
    // An item that begins with a list gets an empty paragraph first.
    assert_eq!(blocks("- - deep")[0]["content"][0]["content"][0], p(&[]));
    // No headings, quotes or rules inside a list: they stay as written.
    assert_eq!(
        blocks("- # not a heading")[0]["content"][0],
        item(&[p(&[text("# not a heading")])])
    );
    assert_eq!(
        blocks("- > quoted")[0]["content"][0],
        item(&[p(&[text("> quoted")])])
    );
}

#[test]
fn very_deep_lists_go_out_as_written() {
    let text: String = (0..40)
        .map(|i| format!("{}- level {i}\n", "  ".repeat(i)))
        .collect();
    let doc = text_to_adf(&text);
    let mut out = String::new();
    all_text(&doc, &mut out);
    assert!(out.contains("- level 39"), "{out}");
    assert_eq!(
        doc.to_string().matches("bulletList").count(),
        MAX_LIST_DEPTH
    );
    // Thousands of markers on one line must not exhaust the stack.
    text_to_adf(&format!("{}end", "- ".repeat(20_000)));
    text_to_adf(&format!("{}end", "> ".repeat(20_000)));
}

#[test]
fn fenced_code_blocks_keep_language_and_content() {
    assert_eq!(
        blocks("```rust\nfn main() {\n    **no marks**\n}\n```"),
        json!([{"type": "codeBlock", "attrs": {"language": "rust"},
            "content": [text("fn main() {\n    **no marks**\n}")]}])
    );
    assert_eq!(
        blocks("```\nplain\n```"),
        json!([{"type": "codeBlock", "content": [text("plain")]}])
    );
    assert_eq!(blocks("```\n```"), json!([{"type": "codeBlock"}]));
    assert_eq!(
        blocks("- item\n\n  ```sh\n  ls\n  ```")[0]["content"][0]["content"][1],
        json!({"type": "codeBlock", "attrs": {"language": "sh"}, "content": [text("ls")]})
    );
}

#[test]
fn inline_formatting_becomes_marks() {
    assert_eq!(
        blocks("a `x()` **bold** and *italic* ***both***"),
        json!([p(&[
            text("a "),
            marked("x()", &["code"]),
            text(" "),
            marked("bold", &["strong"]),
            text(" and "),
            marked("italic", &["em"]),
            text(" "),
            marked("both", &["strong", "em"]),
        ])])
    );
    // ADF allows no bold or italic on code, and no mark twice.
    assert_eq!(
        blocks("**run `ls`**"),
        json!([p(&[marked("run ", &["strong"]), marked("ls", &["code"])])])
    );
    assert_eq!(
        blocks("**a __b__ c**"),
        json!([p(&[marked("a b c", &["strong"])])])
    );
}

#[test]
fn formatting_works_in_headings_and_tight_items() {
    assert_eq!(
        blocks("## A **b**")[0]["content"],
        json!([text("A "), marked("b", &["strong"])])
    );
    assert_eq!(
        blocks("- **b** c")[0]["content"][0],
        item(&[p(&[marked("b", &["strong"]), text(" c")])])
    );
}

#[test]
fn web_and_mail_links_become_links() {
    assert_eq!(
        blocks("[docs](https://example.com/a) [mail](mailto:dummy@acme.example)"),
        json!([p(&[
            linked("docs", "https://example.com/a"),
            text(" "),
            linked("mail", "mailto:dummy@acme.example"),
        ])])
    );
    assert_eq!(
        blocks("<http://example.com> <dummy@acme.example>"),
        json!([p(&[
            linked("http://example.com", "http://example.com"),
            text(" "),
            linked("dummy@acme.example", "mailto:dummy@acme.example"),
        ])])
    );
    assert_eq!(
        blocks("[](https://example.com) ![shot](https://example.com/s.png)"),
        json!([p(&[
            linked("https://example.com", "https://example.com"),
            text(" "),
            linked("shot", "https://example.com/s.png"),
        ])])
    );
    // Two links to one address in a row join without the address showing up.
    assert_eq!(
        blocks("[a](https://example.com)[b](https://example.com)"),
        json!([p(&[linked("ab", "https://example.com")])])
    );
    assert_eq!(
        blocks("[a](https://example.com \"Title\")")[0]["content"][0]["marks"][0]["attrs"],
        json!({"href": "https://example.com", "title": "Title"})
    );
    // Formatting and code inside a link.
    assert_eq!(
        blocks("[`x`](https://example.com)")[0]["content"][0]["marks"],
        json!([{"type": "link", "attrs": {"href": "https://example.com"}}, {"type": "code"}])
    );
}

#[test]
fn other_link_targets_stay_as_written() {
    for line in [
        "[click](javascript:alert(1))",
        "see [the file](docs/a.md) now",
        "![logo](logo.png)",
        "[x](ftp://example.com)",
        "[](#anchor)",
        "<file:///etc/hosts>",
    ] {
        assert_eq!(blocks(line), json!([p(&[text(line)])]), "{line}");
    }
    // An image inside a link keeps both addresses.
    assert_eq!(
        blocks("[![b](https://example.com/b.png)](https://example.com)"),
        json!([p(&[linked(
            "![b](https://example.com/b.png)",
            "https://example.com"
        )])])
    );
}

#[test]
fn what_is_not_converted_goes_out_as_written() {
    assert_eq!(
        blocks("> quoted\n> more"),
        json!([p(&[text("> quoted"), br(), text("> more")])])
    );
    assert_eq!(
        blocks("a\n\n---\n\nb"),
        json!([p(&[text("a")]), p(&[text("---")]), p(&[text("b")])])
    );
    assert_eq!(
        blocks("| a | b |\n|---|---|\n| 1 | 2 |"),
        json!([p(&[
            text("| a | b |"),
            br(),
            text("|---|---|"),
            br(),
            text("| 1 | 2 |"),
        ])])
    );
    for line in [
        "Use <b>tags</b> here",
        "<!-- a note -->",
        "<div>block</div>",
        "~~old~~ - [ ] open",
    ] {
        assert_eq!(blocks(line), json!([p(&[text(line)])]), "{line}");
    }
}

#[test]
fn reference_definitions_are_not_swallowed() {
    assert_eq!(
        blocks("[TODO]: later"),
        json!([p(&[text("[TODO]: later")])])
    );
    assert_eq!(
        blocks("[a]: https://example.com/1\n\n[a]: https://example.com/2\n\nsee [a]"),
        json!([
            p(&[text("[a]: https://example.com/1")]),
            p(&[text("[a]: https://example.com/2")]),
            p(&[text("see [a]")]),
        ])
    );
    // Inside a block that goes out as written, no added backslash shows.
    assert_eq!(
        blocks("> [a]: b\n\n- [c]: d"),
        json!([
            p(&[text("> [a]: b")]),
            {"type": "bulletList", "content": [item(&[p(&[text("[c]: d")])])]},
        ])
    );
}

#[test]
fn no_word_gets_lost() {
    let source = "# Head #\n\
        Intro with <span>html</span> and [rel](a/b.md).\n\
        \n\
        [ref]: elsewhere\n\
        \n\
        > quote\n\
        \x20  continued\n\
        \n\
        * first\n\
        \x20  - nested `code`\n\
        \n\
        \x20       indented block\n\
        \n\
        ```js title\n\
        unclosed fence";
    let mut out = String::new();
    all_text(&text_to_adf(source), &mut out);
    for word in source.split(|c: char| !c.is_alphanumeric()) {
        assert!(out.contains(word), "{word:?} is missing in {out}");
    }
}
