use super::*;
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
    assert_eq!(app.rows()[1].kind, RowKind::Heading(Section::Items(1)));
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
    assert_eq!(
        app.selected_row().unwrap().kind,
        RowKind::Heading(Section::Items(1))
    );
    assert_eq!(app.selected_flag, None);
    app.collapse_or_jump_to_parent();
    assert!(!app.selected_row().unwrap().expanded);
    app.collapse_or_jump_to_parent();
    assert_eq!(app.selected_row().unwrap().kind, RowKind::Command);
}

#[test]
fn commands_open_before_items_and_fold_independently() {
    let mut root = command("tool");
    root.subcommands.push(command("child"));
    let mut app = App::new("tool".into(), root);
    assert_eq!(
        app.rows()
            .iter()
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>(),
        ["tool", "COMMANDS (1)", "child", "FLAGS (1)"]
    );
    assert!(!app.rows()[3].expanded);
    app.select_index(2);
    assert_eq!(app.selection_command().as_deref(), Some("tool child"));
    app.collapse_or_jump_to_parent();
    assert_eq!(
        app.selected_row().unwrap().kind,
        RowKind::Heading(Section::Commands)
    );
    app.collapse_or_jump_to_parent();
    assert_eq!(app.rows()[2].name, "FLAGS (1)");
    assert_eq!(app.toggle_expand_row(2), None);
    assert_eq!(app.rows()[3].kind, RowKind::Item((1, 0)));
    assert_eq!(app.expand_selected(), None);
    app.ensure_rows_fresh();
    assert_eq!(app.rows()[2].name, "child");
    assert_eq!(app.rows()[4].kind, RowKind::Item((1, 0)));
    app.select_index(2);
    app.expand_selected();
    app.ensure_rows_fresh();
    assert!(app.rows()[3].expanded);
    app.select_index(4);
    app.toggle_expand_row(1);
    assert_eq!(app.selected_row().unwrap().name, "COMMANDS (1)");
    assert_eq!(app.selection_command().as_deref(), Some("tool"));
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

#[test]
fn collapsed_sections_keep_mouse_indices_on_the_drawn_rows() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let mut root = command("tool");
    root.entities = (0..40)
        .map(|i| {
            let mut flag = Entity::new(EntityKind::Flag, Provenance::default());
            flag.spellings.push(Spelling::long(format!("flag-{i}")));
            flag
        })
        .collect();
    let mut app = App::new("tool".into(), root);
    app.tree_viewport = 28;
    app.select_index(2);
    app.wheel_tree(3);
    app.collapse_or_jump_to_parent();
    app.collapse_or_jump_to_parent();
    assert_eq!(app.rows().len(), 2);
    assert_eq!(
        app.tree_scroll, 0,
        "collapsed rows must clamp the mouse index offset"
    );
    let regions = crate::layout::compute(ratatui::layout::Rect::new(0, 0, 110, 34), Focus::Tree);
    let tree = regions.tree.unwrap();
    let click = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: tree.x + 3,
        row: tree.y + 2,
        modifiers: KeyModifiers::NONE,
    };
    assert_eq!(crate::event::handle_mouse(&mut app, click, &regions), None);
    app.ensure_rows_fresh();
    assert_eq!(app.rows().len(), 42);
    let item_click = MouseEvent {
        column: tree.x + 9,
        row: tree.y + 3,
        ..click
    };
    crate::event::handle_mouse(&mut app, item_click, &regions);
    assert_eq!(app.selected_row().unwrap().kind, RowKind::Item((1, 0)));
}
