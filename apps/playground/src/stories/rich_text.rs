use cockpit_core::{Person, adf};
use feature_ui::*;
use leptos::prelude::*;
use serde_json::json;

use super::{Story, common::Section, sample};

pub const STORY: Story = Story {
    id: "rich-text",
    title: "Jira-Text",
    group: "Beispiele",
    description: "Beschreibungen und Kommentare aus Jira (ADF) als echte Elemente: Listen, Code, Tabellen, Hinweisfelder, Links und Platzhalter für Anhänge. Unbekanntes wird als Text gezeigt, unsichere Links nie als Link.",
    api: "<RichText doc> · .ui-rich · .ui-rich__panel[data-kind] · .ui-rich__code · <CommentBubble rich>",
    render,
};

fn text(t: &str) -> serde_json::Value {
    json!({"type": "text", "text": t})
}

fn para(t: &str) -> serde_json::Value {
    json!({"type": "paragraph", "content": [text(t)]})
}

fn item(t: &str) -> serde_json::Value {
    json!({"type": "listItem", "content": [para(t)]})
}

fn sample() -> adf::Doc {
    let marked = |t: &str, m: serde_json::Value| json!({"type": "text", "text": t, "marks": [m]});
    let value = json!({"type": "doc", "version": 1, "content": [
        {"type": "heading", "attrs": {"level": 1}, "content": [text("Überschrift 1")]},
        {"type": "heading", "attrs": {"level": 3}, "content": [text("Überschrift 3")]},
        {"type": "paragraph", "content": [
            marked("fett", json!({"type": "strong"})), text(" · "),
            marked("kursiv", json!({"type": "em"})), text(" · "),
            marked("Code", json!({"type": "code"})), text(" · "),
            marked("durchgestrichen", json!({"type": "strike"})), text(" · "),
            marked("unterstrichen", json!({"type": "underline"})), text(" · "),
            marked("Link", json!({"type": "link", "attrs": {"href": "https://example.com"}})), text(" · "),
            marked("unsicherer Link", json!({"type": "link", "attrs": {"href": "javascript:alert(1)"}})),
            {"type": "hardBreak"},
            {"type": "mention", "attrs": {"id": "x", "text": "@Mira Keller"}}, text(" "),
            {"type": "emoji", "attrs": {"shortName": ":tada:", "text": "🎉"}}, text(" "),
            {"type": "status", "attrs": {"text": "In Arbeit", "color": "blue"}}, text(" "),
            {"type": "date", "attrs": {"timestamp": "1731110400000"}}, text(" "),
            {"type": "inlineCard", "attrs": {"url": "https://example.com/BAU-1"}},
        ]},
        {"type": "orderedList", "content": [
            item("Erster Schritt"),
            {"type": "listItem", "content": [para("Zweiter Schritt"),
                {"type": "bulletList", "content": [item("Unterpunkt A"), item("Unterpunkt B")]}]},
        ]},
        {"type": "codeBlock", "attrs": {"language": "rust"}, "content": [text("fn main() {\n    println!(\"Hallo\");\n}")]},
        {"type": "blockquote", "content": [para("Ein Zitat.")]},
        {"type": "rule"},
        {"type": "table", "content": [
            {"type": "tableRow", "content": [
                {"type": "tableHeader", "content": [para("Name")]},
                {"type": "tableHeader", "content": [para("Wert")]}]},
            {"type": "tableRow", "content": [
                {"type": "tableCell", "content": [para("Abstand")]},
                {"type": "tableCell", "content": [para("8 px")]}]},
        ]},
        {"type": "panel", "attrs": {"panelType": "info"}, "content": [para("Info-Feld")]},
        {"type": "panel", "attrs": {"panelType": "success"}, "content": [para("Erfolg-Feld")]},
        {"type": "panel", "attrs": {"panelType": "warning"}, "content": [para("Warn-Feld")]},
        {"type": "panel", "attrs": {"panelType": "error"}, "content": [para("Fehler-Feld")]},
        {"type": "mediaSingle", "content": [{"type": "media", "attrs": {"type": "file", "id": "1", "alt": "screenshot.png"}}]},
        {"type": "unbekannterKnoten", "content": [para("Unbekannter Knoten: nur sein Text.")]},
    ]});
    adf::parse(&value, "").expect("valid sample")
}

fn render() -> AnyView {
    // Sample data: the description of BAU-142 and its comment, as the app shows them.
    let ticket = sample::item("BAU-142");
    let description = ticket.description_rich.clone().unwrap_or_default();
    let comment = ticket
        .comments
        .first()
        .cloned()
        .expect("sample comment on BAU-142");
    // The texts of the view are prepared here: the view macro moves what it uses.
    let lena = comment.author.clone();
    let lena_name = lena.name_in(lang());
    let lena_initials = lena.initials_in(lang());
    let lena_text = comment.text_in(lang());
    let lena_rich = comment.rich.clone().unwrap_or_default();
    let lena_time = comment.time.clone();
    let me = Person::me();
    let me_name = me.name_in(lang());
    let me_initials = me.initials_in(lang());
    // The last section is the story's own text: the sample data has no unsafe links, status
    // lozenges or unknown nodes, and this text shows every element the view handles.
    view! {
        <Section title="Beschreibung" api="<RichText doc>">
            <Card>
                <CardBody>
                    <RichText doc=description />
                </CardBody>
            </Card>
        </Section>

        <Section title="Kommentar" api="<CommentBubble rich>">
            <VStack spacing="12px">
                <CommentBubble
                    who=lena_name
                    initials=lena_initials
                    time=lena_time
                    text=lena_text
                    rich=lena_rich
                />
                <CommentBubble
                    who=me_name
                    initials=me_initials
                    time="gerade eben"
                    text="Reiner Text bleibt lesbar."
                    own=true
                />
            </VStack>
        </Section>

        <Section title="Alle Elemente" api="<RichText doc> · eigener Beispieltext">
            <Card>
                <CardBody>
                    <RichText doc=sample() />
                </CardBody>
            </Card>
        </Section>
    }
    .into_any()
}
