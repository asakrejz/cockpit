use feature_ui::*;
use leptos::prelude::*;

use super::{Story, common::Section, sample};

pub const STORY: Story = Story {
    id: "markdown",
    title: "GitHub-Text",
    group: "Beispiele",
    description: "Beschreibungen und Kommentare aus GitHub (Markdown) als echte Elemente: Überschriften, Listen, Aufgabenlisten, Code, Tabellen, Zitate und Links. Rohes HTML wird nie ausgeführt (Text oder weggelassen), Links nur mit http, https oder mailto, Bilder nur als Link.",
    api: "<Markdown text class> · .ui-rich · .ui-md__task · .ui-rich__code",
    render,
};

const SAMPLE: &str = r#"# Fokus-Ring ergänzen

Dieser PR ergänzt den **Fokus-Ring** für alle *Steuerelemente* – siehe [Issue](https://example.com/issues/1), `focus-visible` und ~~alte Regel~~.
Zeilenumbrüche bleiben wie auf GitHub sichtbar.

## Checkliste

- [x] Tokens ergänzt
- [ ] Doku aktualisieren
- [ ] Screenshot im PR
- normaler Punkt

1. Erster Schritt
2. Zweiter Schritt
   - Unterpunkt

```rust
fn main() {
    println!("Hallo");
}
```

> Ein Zitat aus der Diskussion.

| Name   | Wert | Rechts |
|:-------|:----:|-------:|
| Abstand | 8 px | 1 |
| Radius  | 12 px | 22 |

---

Unsicherer Link: [klick](javascript:alert(1)) · Bild: ![Screenshot](https://example.com/shot.png)

<!-- Kommentar aus der PR-Vorlage, wird weggelassen -->
<script>alert(1)</script>
"#;

fn render() -> AnyView {
    // Sample data: the description of pull request #87 and a comment on it, as the app shows them.
    let description = sample::review(87).description;
    let comment = sample::item("acme/app#87")
        .comments
        .first()
        .cloned()
        .expect("sample comment on #87");
    // The last section is the story's own text: the sample data has no tables, task lists or
    // links of every kind, and this text shows every element the view handles.
    view! {
        <Section title="PR-Beschreibung" api="<Markdown text>">
            <Card>
                <CardBody>
                    <Markdown text=description />
                </CardBody>
            </Card>
        </Section>

        <Section title="Kommentar" api="<Markdown text class=\"t-subheadline\">">
            <Card>
                <CardBody>
                    <Markdown text=comment.text_in(lang()) class="t-subheadline" />
                </CardBody>
            </Card>
        </Section>

        <Section title="Alle Elemente" api="<Markdown text> · eigener Beispieltext">
            <Card>
                <CardBody>
                    <Markdown text=SAMPLE />
                </CardBody>
            </Card>
        </Section>
    }
    .into_any()
}
