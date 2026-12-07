use super::place::{Anchor, place};

fn field(top: f64) -> Anchor {
    Anchor {
        top,
        bottom: top + 44.0,
        left: 600.0,
        width: 680.0,
    }
}

#[test]
fn opens_below_the_field_when_there_is_room() {
    let p = place(field(100.0), 900.0);
    assert_eq!(p.top, Some(148.0));
    assert_eq!(p.bottom, None);
    assert_eq!(p.room, 900.0 - 144.0 - 12.0);
    assert_eq!((p.left, p.width), (600.0, 680.0));
}

#[test]
fn opens_above_the_field_near_the_bottom_edge() {
    let p = place(field(800.0), 900.0);
    assert_eq!(p.top, None);
    assert_eq!(p.bottom, Some(104.0));
    assert_eq!(p.room, 788.0);
}

#[test]
fn stays_below_when_little_room_is_left_on_both_sides() {
    // 100 px below, 80 px above: the larger side wins.
    let p = place(field(92.0), 248.0);
    assert!(p.top.is_some());
    assert_eq!(p.room, 248.0 - 136.0 - 12.0);
}

#[test]
fn room_is_never_negative() {
    let p = place(field(1000.0), 900.0);
    assert!(p.room >= 0.0);
    let p = place(field(-200.0), 900.0);
    assert!(p.room >= 0.0);
}

#[test]
fn css_names_only_the_edge_in_use() {
    let down = place(field(100.0), 900.0).css();
    assert!(down.contains("--combo-top: 148px;"));
    assert!(!down.contains("--combo-bottom"));
    let up = place(field(800.0), 900.0).css();
    assert!(up.contains("--combo-bottom: 104px;"));
    assert!(!up.contains("--combo-top"));
    assert!(up.contains("--combo-width: 680px;"));
}
