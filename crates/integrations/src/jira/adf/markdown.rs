//! A Markdown subset → ADF, for the texts that go out to Jira.
//!
//! Converted: paragraphs (every line break is kept), headings, bullet and ordered lists,
//! code blocks, inline code, bold, italic and links to `http`, `https` or `mailto`.
//! Everything else (quotes, rules, tables, raw HTML, other link targets, …) goes out as the
//! characters that were written, so no text gets lost. The result stays within what the ADF
//! schema allows: Jira refuses a whole request over one node in the wrong place.

use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, CowStr, Event, Parser, Tag, TagEnd};
use serde_json::{Value, json};

/// Deepest list that is still sent as a list; anything below goes out as written.
const MAX_LIST_DEPTH: usize = 6;

/// Text → ADF document for a description or a comment.
///
/// ```
/// use cockpit_integrations::jira::text_to_adf;
/// let doc = text_to_adf("# Title\n\nSome **bold** text");
/// assert_eq!(doc["content"][0]["type"], "heading");
/// assert_eq!(doc["content"][1]["content"][1]["marks"][0]["type"], "strong");
/// ```
pub fn text_to_adf(text: &str) -> Value {
    let (source, escapes) = escape_reference_definitions(text.replace("\r\n", "\n"));
    let events: Vec<_> = Parser::new(&source).into_offset_iter().collect();
    let mut converter = Converter {
        source: &source,
        escapes,
        events: events.into_iter(),
    };
    let content = converter.blocks(0);
    json!({"type": "doc", "version": 1, "content": content})
}

/// A line such as `[note]: later` is a link reference definition, which the parser swallows
/// without a trace. Escaping its bracket keeps it as text. Returns the new source and where
/// the added backslashes are.
fn escape_reference_definitions(mut source: String) -> (String, Vec<usize>) {
    let mut escapes: Vec<usize> = Vec::new();
    loop {
        let mut brackets: Vec<usize> = Parser::new(&source)
            .reference_definitions()
            .iter()
            .filter_map(|(_, d)| source[d.span.start..].find('[').map(|i| d.span.start + i))
            .collect();
        if brackets.is_empty() {
            return (source, escapes);
        }
        brackets.sort_unstable();
        // From the back, so that the positions still to be used do not move.
        for &at in brackets.iter().rev() {
            source.insert(at, '\\');
            for e in escapes.iter_mut().filter(|e| **e >= at) {
                *e += 1;
            }
        }
        escapes.extend(brackets.iter().enumerate().map(|(i, at)| at + i));
    }
}

/// The address if it may be a link target.
fn link_target(url: &str) -> Option<&str> {
    let lower = url.to_ascii_lowercase();
    let rest = ["http://", "https://", "mailto:"]
        .iter()
        .find_map(|scheme| lower.strip_prefix(scheme))?;
    let ok = !rest.is_empty() && !url.chars().any(|c| c.is_control() || c.is_whitespace());
    ok.then_some(url)
}

/// A mark or link that is open at the current position.
enum Open {
    Strong,
    Em,
    Link {
        mark: Value,
        url: String,
        /// [`Line::added`] at the start of the link, to notice a link without any text.
        before: usize,
    },
}

/// The inline content of one block while it is collected.
#[derive(Default)]
struct Line {
    nodes: Vec<Value>,
    open: Vec<Open>,
    /// How many pieces of text were added, joined ones included.
    added: usize,
}

impl Line {
    fn marks(&self, code: bool) -> Vec<Value> {
        let mut marks = Vec::new();
        let link = self.open.iter().find_map(|o| match o {
            Open::Link { mark, .. } => Some(mark.clone()),
            _ => None,
        });
        marks.extend(link);
        if code {
            // ADF allows no other formatting on code than a link.
            marks.push(json!({"type": "code"}));
            return marks;
        }
        if self.open.iter().any(|o| matches!(o, Open::Strong)) {
            marks.push(json!({"type": "strong"}));
        }
        if self.open.iter().any(|o| matches!(o, Open::Em)) {
            marks.push(json!({"type": "em"}));
        }
        marks
    }

    fn hard_break(&mut self) {
        self.nodes.push(json!({"type": "hardBreak"}));
    }

    /// Adds text, split into `hardBreak`s at line ends and joined with a neighbor that is
    /// formatted the same way.
    fn text(&mut self, text: &str, code: bool) {
        let marks = self.marks(code);
        for (i, part) in text.split('\n').enumerate() {
            if i > 0 {
                self.hard_break();
            }
            if part.is_empty() {
                continue;
            }
            self.added += 1;
            let mut node = json!({"type": "text", "text": part});
            if !marks.is_empty() {
                node["marks"] = Value::Array(marks.clone());
            }
            if let Some(last) = self.nodes.last_mut()
                && last["type"] == "text"
                && last["marks"] == node["marks"]
                && let Value::String(joined) = &mut last["text"]
            {
                joined.push_str(part);
            } else {
                self.nodes.push(node);
            }
        }
    }

    fn close(&mut self) {
        // A link with an empty label shows its address.
        if let Some(Open::Link { url, before, .. }) = self.open.last()
            && *before == self.added
        {
            let url = url.clone();
            self.text(&url, false);
        }
        self.open.pop();
    }

    fn in_link(&self) -> bool {
        self.open.iter().any(|o| matches!(o, Open::Link { .. }))
    }

    /// The paragraph collected so far, if there is any content.
    fn take_paragraph(&mut self) -> Option<Value> {
        (!self.nodes.is_empty()).then(|| paragraph(std::mem::take(&mut self.nodes)))
    }
}

fn paragraph(content: Vec<Value>) -> Value {
    json!({"type": "paragraph", "content": content})
}

struct Converter<'a> {
    source: &'a str,
    /// Positions of the backslashes [`escape_reference_definitions`] added.
    escapes: Vec<usize>,
    events: std::vec::IntoIter<(Event<'a>, Range<usize>)>,
}

impl<'a> Converter<'a> {
    /// The blocks up to the end of the current container. `lists` is the number of lists
    /// around them: only outside of lists is a heading allowed.
    fn blocks(&mut self, lists: usize) -> Vec<Value> {
        let mut out = Vec::new();
        // Text of a tight list item, which comes without a paragraph around it.
        let mut line = Line::default();
        while let Some((event, range)) = self.events.next() {
            match event {
                Event::Start(tag @ (Tag::Strong | Tag::Emphasis)) => {
                    self.inline(Event::Start(tag), range, &mut line);
                }
                Event::Start(tag @ (Tag::Link { .. } | Tag::Image { .. })) => {
                    self.inline(Event::Start(tag), range, &mut line);
                }
                Event::End(TagEnd::Strong | TagEnd::Emphasis | TagEnd::Link | TagEnd::Image) => {
                    line.close();
                }
                Event::End(_) => break,
                Event::Start(tag) => {
                    out.extend(line.take_paragraph());
                    let block = self.block(tag, range, lists);
                    out.push(block);
                }
                Event::Rule => {
                    out.extend(line.take_paragraph());
                    out.push(self.as_written(range));
                }
                other => self.inline(other, range, &mut line),
            }
        }
        out.extend(line.take_paragraph());
        out
    }

    /// One block whose start has just been read.
    fn block(&mut self, tag: Tag<'a>, range: Range<usize>, lists: usize) -> Value {
        match tag {
            Tag::Paragraph => paragraph(self.inlines()),
            Tag::Heading { level, .. } if lists == 0 => {
                let content = self.inlines();
                if content.is_empty() {
                    return self.as_written(range);
                }
                json!({"type": "heading", "attrs": {"level": level as u8}, "content": content})
            }
            Tag::CodeBlock(kind) => self.code_block(kind),
            Tag::List(start) if lists < MAX_LIST_DEPTH => self.list(start, lists + 1),
            _ => {
                self.skip();
                self.as_written(range)
            }
        }
    }

    /// The content of a paragraph or heading.
    fn inlines(&mut self) -> Vec<Value> {
        let mut line = Line::default();
        while let Some((event, range)) = self.events.next() {
            match event {
                Event::End(TagEnd::Strong | TagEnd::Emphasis | TagEnd::Link | TagEnd::Image) => {
                    line.close();
                }
                Event::End(_) => break,
                other => self.inline(other, range, &mut line),
            }
        }
        line.nodes
    }

    fn inline(&mut self, event: Event<'a>, range: Range<usize>, line: &mut Line) {
        match event {
            Event::Text(t) | Event::InlineHtml(t) | Event::Html(t) => line.text(&t, false),
            Event::Code(t) => line.text(&t, true),
            Event::SoftBreak | Event::HardBreak => line.hard_break(),
            Event::Start(Tag::Strong) => line.open.push(Open::Strong),
            Event::Start(Tag::Emphasis) => line.open.push(Open::Em),
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                ..
            }) => {
                // `<name@acme.example>` comes without its scheme.
                let url = if link_type == pulldown_cmark::LinkType::Email {
                    CowStr::from(format!("mailto:{dest_url}"))
                } else {
                    dest_url
                };
                self.link(&url, &title, range, line);
            }
            Event::Start(Tag::Image {
                dest_url, title, ..
            }) => self.link(&dest_url, &title, range, line),
            // No other event can occur without the parser extensions.
            _ => {}
        }
    }

    /// A link or image. Without an allowed target, or inside another link, it stays as written.
    fn link(&mut self, url: &str, title: &str, range: Range<usize>, line: &mut Line) {
        match link_target(url) {
            Some(url) if !line.in_link() => {
                let mut attrs = json!({"href": url});
                if !title.is_empty() {
                    attrs["title"] = Value::String(title.to_string());
                }
                line.open.push(Open::Link {
                    mark: json!({"type": "link", "attrs": attrs}),
                    url: url.to_string(),
                    before: line.added,
                });
            }
            _ => {
                self.skip();
                let written = self.written(range);
                for (i, part) in written.split('\n').enumerate() {
                    if i > 0 {
                        line.hard_break();
                    }
                    // Continuation lines carry the indentation of their list item.
                    line.text(part.trim_start(), false);
                }
            }
        }
    }

    fn code_block(&mut self, kind: CodeBlockKind<'a>) -> Value {
        let mut text = String::new();
        for (event, _) in self.events.by_ref() {
            match event {
                Event::Text(t) => text.push_str(&t),
                Event::End(_) => break,
                _ => {}
            }
        }
        let text = text.strip_suffix('\n').unwrap_or(&text);
        let mut block = json!({"type": "codeBlock"});
        if let CodeBlockKind::Fenced(info) = kind
            && !info.trim().is_empty()
        {
            block["attrs"] = json!({"language": info.trim()});
        }
        if !text.is_empty() {
            block["content"] = json!([{"type": "text", "text": text}]);
        }
        block
    }

    fn list(&mut self, start: Option<u64>, lists: usize) -> Value {
        let mut items = Vec::new();
        while let Some((Event::Start(Tag::Item), _)) = self.events.next() {
            let mut content = self.blocks(lists);
            // A list item has to begin with a paragraph or a code block.
            let begins_well = content
                .first()
                .is_some_and(|b| b["type"] == "paragraph" || b["type"] == "codeBlock");
            if !begins_well {
                content.insert(0, paragraph(Vec::new()));
            }
            items.push(json!({"type": "listItem", "content": content}));
        }
        match start {
            None => json!({"type": "bulletList", "content": items}),
            Some(1) => json!({"type": "orderedList", "content": items}),
            Some(n) => json!({"type": "orderedList", "attrs": {"order": n}, "content": items}),
        }
    }

    /// Reads past the end of the element whose start has just been read.
    fn skip(&mut self) {
        let mut depth = 0usize;
        for (event, _) in self.events.by_ref() {
            match event {
                Event::Start(_) => depth += 1,
                Event::End(_) if depth == 0 => break,
                Event::End(_) => depth -= 1,
                _ => {}
            }
        }
    }

    /// The source of `range` as the person wrote it.
    fn written(&self, range: Range<usize>) -> String {
        let mut out = String::new();
        let mut from = range.start;
        for &at in self.escapes.iter().filter(|at| range.contains(at)) {
            out.push_str(&self.source[from..at]);
            from = at + 1;
        }
        out.push_str(&self.source[from..range.end]);
        out.truncate(out.trim_end().len());
        out
    }

    /// A block that is not converted: a paragraph with its lines as written.
    fn as_written(&self, range: Range<usize>) -> Value {
        let mut line = Line::default();
        for (i, part) in self.written(range).split('\n').enumerate() {
            if i > 0 {
                line.hard_break();
            }
            line.text(part.trim_end(), false);
        }
        paragraph(line.nodes)
    }
}

#[cfg(test)]
mod tests;
