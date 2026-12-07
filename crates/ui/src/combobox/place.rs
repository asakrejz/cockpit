//! Where the suggestion list of a [`Combobox`](super::Combobox) floats: below the field, or
//! above it when the room below is too small and the room above is larger. Pure, in CSS pixels
//! of the viewport.

/// Space between the field and the list.
const GAP: f64 = 4.0;
/// Space the list keeps from the edge of the viewport.
const MARGIN: f64 = 8.0;
/// Below the field this much room is enough; with less the larger side wins.
const ENOUGH: f64 = 220.0;

/// The box of the field (as `getBoundingClientRect` gives it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub top: f64,
    pub bottom: f64,
    pub left: f64,
    pub width: f64,
}

/// Where the list goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Distance of the list's top edge from the top of the viewport (opens downwards).
    pub top: Option<f64>,
    /// Distance of the list's bottom edge from the bottom of the viewport (opens upwards).
    pub bottom: Option<f64>,
    pub left: f64,
    pub width: f64,
    /// The height the list may take at most.
    pub room: f64,
}

impl Placement {
    /// The CSS custom properties that `.ui-combo__list` reads.
    pub fn css(&self) -> String {
        let edge = match (self.top, self.bottom) {
            (Some(top), _) => format!("--combo-top: {top}px;"),
            (None, Some(bottom)) => format!("--combo-bottom: {bottom}px;"),
            (None, None) => String::new(),
        };
        format!(
            "{edge} --combo-left: {}px; --combo-width: {}px; --combo-room: {}px;",
            self.left, self.width, self.room
        )
    }
}

/// Below the field if there is enough room there (or at least as much as above), else above it.
pub fn place(anchor: Anchor, viewport_height: f64) -> Placement {
    let below = (viewport_height - anchor.bottom - GAP - MARGIN).max(0.0);
    let above = (anchor.top - GAP - MARGIN).max(0.0);
    let down = below >= ENOUGH || below >= above;
    Placement {
        top: down.then_some(anchor.bottom + GAP),
        bottom: (!down).then_some(viewport_height - anchor.top + GAP),
        left: anchor.left,
        width: anchor.width,
        room: if down { below } else { above },
    }
}
