use super::search_tests::{cmd, prov, type_query, with_flag};
use super::*;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{backend::TestBackend, style::Modifier, Terminal};

fn tree() -> CommandNode {
    let mut root = cmd("tool");
    let mut group = cmd("group");
    group.subcommands = vec![with_flag(cmd("nested"), "squash")];
    root.subcommands = vec![group, with_flag(cmd("commit"), "squash"), cmd("squash")];
    root
}

#[test]
fn result_rows_are_flat_ranked_and_follow_the_chosen_item() {
    for wide in [false, true] {
        let mut app = App::new("tool".into(), tree());
        app.focus_search();
        if wide {
            app.cycle_search_mode();
        }
        type_query(&mut app, "squash");
        assert_eq!(app.rows().len(), 3);
        assert_eq!(app.rows()[0].name, "squash");
        assert!(app.rows().iter().all(|r| r.depth == 0 && !r.has_children));
        app.move_down();
        assert_eq!(app.selected_row().unwrap().name, "--squash");
        assert_eq!(app.selected_path().unwrap(), ["tool", "commit"]);
        assert!(app.selected_entity().is_some());
        assert_eq!(app.expand_selected(), None);
        let chosen = app.selected_target();
        app.accept_search();
        assert_eq!(app.selected_target(), chosen);
        app.sort_focused();
        assert_eq!(app.selected_target(), chosen);
        assert!(app.results_tree_order);
        assert_eq!(app.rows()[0].path, ["tool", "group", "nested"]);
        app.sort_focused();
        assert!(!app.results_tree_order);
        assert_eq!(app.rows()[0].name, "squash");
    }
}

#[test]
fn tree_order_places_parent_items_after_their_subcommands() {
    let mut app = App::new("tool".into(), with_flag(tree(), "squash"));
    app.focus_search();
    type_query(&mut app, "squash");
    app.accept_search();
    app.sort_focused();
    let paths: Vec<_> = app.rows().iter().map(|r| r.path.join(" ")).collect();
    assert_eq!(
        paths,
        ["tool group nested", "tool commit", "tool squash", "tool"]
    );
}

#[test]
fn enter_reveals_the_exact_item_then_prints_on_the_next_enter() {
    let mut app = App::new("tool".into(), tree());
    app.print_selection = true;
    app.toggle_expand_row(1);
    app.focus_search();
    type_query(&mut app, "--squash");
    let down = KeyEvent::from(KeyCode::Down);
    assert_eq!(crate::event::handle_key(&mut app, down), None);
    assert_eq!(app.focus, Focus::Search, "still typing");
    let target = app.selected_target();
    let enter = KeyEvent::from(KeyCode::Enter);
    assert_eq!(crate::event::handle_key(&mut app, enter), None);
    assert!(!app.showing_results());
    assert_eq!(app.selected_target(), target);
    assert_eq!(app.selected_row().unwrap().depth, 6);
    assert!(app
        .rows()
        .iter()
        .any(|r| r.kind == RowKind::Heading(Section::Items(1)) && r.expanded));
    assert_eq!(
        crate::event::handle_key(&mut app, enter),
        Some(Effect::PrintSelection("tool group nested --squash".into()))
    );
    assert_eq!(app.search_query, "--squash");
    app.focus_search();
    assert!(app.showing_results());
    assert_eq!(app.search_query, "--squash");
}

#[test]
fn escape_restores_an_item_and_the_wheel_viewport() {
    let mut root = cmd("tool");
    root.entities
        .push(mandible_core::Entity::flag_long("color", prov()));
    let mut app = App::new("tool".into(), root);
    app.select_index(2);
    app.tree_viewport = 1;
    app.wheel_tree(-2);
    let target = app.selected_target();
    let viewport = (app.tree_scroll, app.tree_wheel_anchor);
    app.focus_search();
    type_query(&mut app, "color");
    app.accept_search();
    app.clear_filter();
    assert_eq!(app.selected_target(), target);
    assert_eq!((app.tree_scroll, app.tree_wheel_anchor), viewport);
    assert_eq!(app.selection_command().as_deref(), Some("tool --color"));
}

#[test]
fn result_view_has_columns_and_no_found_counts_at_every_width() {
    let mut root = cmd("tool");
    let mut child = with_flag(cmd("a-long-command-path"), "squash");
    child.entities[0].description = Some(Text::sanitize("Combine commits into one change"));
    root.subcommands.push(child);
    let mut app = App::new("tool".into(), root);
    app.set_palette(crate::style::Palette::extended());
    app.focus_search();
    type_query(&mut app, "squash");
    for width in [60, 80, 110, 160] {
        let mut terminal = Terminal::new(TestBackend::new(width, 34)).unwrap();
        terminal.draw(|f| crate::render::render(f, &app)).unwrap();
        let buf = terminal.backend().buffer();
        let text = buf.content.iter().map(|c| c.symbol()).collect::<String>();
        assert!(text.contains("results (1)"));
        assert!(text.contains("--squash"));
        assert!(!text.contains(" found"));
        let left = crate::layout::compute(buf.area, app.focus).tree.unwrap();
        assert!((left.y..left.bottom()).all(|y| buf[(left.right() - 1, y)].symbol() != " "));
        let underlined = (left.y + 1..left.bottom() - 1).any(|y| {
            (left.x + 1..left.right() - 1).any(|x| {
                buf[(x, y)]
                    .style()
                    .add_modifier
                    .contains(Modifier::UNDERLINED)
            })
        });
        assert!(underlined);
    }
}

#[test]
fn repeated_spellings_keep_the_matching_rows_own_identity() {
    let mut root = cmd("tool");
    for description in ["first explanation", "second explanation"] {
        let mut flag = mandible_core::Entity::flag_long("same", prov());
        flag.description = Some(Text::sanitize(description));
        root.entities.push(flag);
    }
    let mut app = App::new("tool".into(), root);
    app.focus_search();
    type_query(&mut app, "same");
    assert_eq!(
        app.rows().iter().map(|r| r.kind).collect::<Vec<_>>(),
        [RowKind::Item((1, 0)), RowKind::Item((1, 1))]
    );
    app.cancel_search();
    app.focus_search();
    app.cycle_search_mode();
    type_query(&mut app, "second");
    assert_eq!(app.selected_row().unwrap().kind, RowKind::Item((1, 1)));
    assert_eq!(
        app.selected_entity()
            .unwrap()
            .description
            .as_ref()
            .unwrap()
            .as_str(),
        "second explanation"
    );
}
