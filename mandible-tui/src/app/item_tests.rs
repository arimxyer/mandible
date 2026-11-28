use super::*;
use crate::tree::RowKind;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use mandible_core::{Entity, EntityKind, Provenance, Spelling};

fn command(name: &str) -> CommandNode {
    let mut node = CommandNode::new(name, Provenance::default());
    node.children_filled = true;
    let mut flag = Entity::new(EntityKind::Flag, Provenance::default());
    flag.spellings = vec![Spelling::long("color")];
    node.entities.push(flag);
    node
}

#[test]
fn leaf_commands_open_sections_and_item_keys_never_fill() {
    let mut app = App::new("tool".into(), command("tool"));
    assert!(app.rows()[0].has_children);
    assert_eq!(app.rows()[1].kind, RowKind::Heading(1));
    assert!(app.rows()[1].expanded);
    app.select_index(2);
    assert_eq!(app.selected_row().unwrap().kind, RowKind::Item((1, 0)));
    assert_eq!(app.selected_flag_row, Some((1, 0)));
    assert_eq!(app.expand_selected(), None);
    assert_eq!(app.selection_command().as_deref(), Some("tool --color"));
    assert_eq!(
        crate::event::handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE)
        ),
        Some(Effect::Copy("--color".into()))
    );
    app.detail_scroll_down();
    assert_eq!(app.selected_flag_row, Some((1, 0)));
    assert!(app.selected_flag.is_some());
    app.collapse_or_jump_to_parent();
    assert_eq!(app.selected_row().unwrap().kind, RowKind::Heading(1));
    assert_eq!(app.selected_flag, None);
    app.collapse_or_jump_to_parent();
    assert!(!app.selected_row().unwrap().expanded);
    app.collapse_or_jump_to_parent();
    assert_eq!(app.selected_row().unwrap().kind, RowKind::Command);
}

#[test]
fn commands_with_subcommands_list_closed_headings_before_children() {
    let mut root = command("tool");
    root.subcommands.push(command("child"));
    let mut app = App::new("tool".into(), root);
    assert_eq!(
        app.rows()
            .iter()
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>(),
        ["tool", "FLAGS (1)", "child"]
    );
    assert!(!app.rows()[1].expanded);
    assert_eq!(app.toggle_expand_row(1), None);
    app.ensure_rows_fresh();
    assert_eq!(app.rows()[2].kind, RowKind::Item((1, 0)));
    app.select_index(3);
    app.expand_selected();
    app.ensure_rows_fresh();
    assert_eq!(app.rows()[4].kind, RowKind::Heading(1));
    assert!(app.rows()[4].expanded);
}

#[test]
fn sorting_keeps_the_exact_item_selected() {
    let mut root = command("tool");
    let mut flag = root.entities[0].clone();
    flag.spellings = vec![Spelling::long("alpha")];
    root.entities.push(flag);
    let mut app = App::new("tool".into(), root);
    app.select_index(2);
    app.set_detail_sort(crate::sort::DetailSort::Sections);
    assert_eq!(app.selected_row().unwrap().kind, RowKind::Item((1, 0)));
}
