use super::*;
use crate::{event, layout};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use mandible_core::{Provenance, Text};
use ratatui::{backend::TestBackend, Terminal};

const AREA: Rect = Rect::new(0, 0, 86, 28);

fn example() -> App {
    let mut tool = CommandNode::new("tool", Provenance::default());
    let mut auth = CommandNode::new("auth", Provenance::default());
    let mut login = CommandNode::new("login", Provenance::default());
    login.summary = Some(Text::sanitize(
        "Authenticate with the service using a named profile or an access token",
    ));
    login.children_filled = true;
    auth.subcommands.push(login);
    auth.usage.push(Text::sanitize("tool auth"));
    auth.entities
        .push(Entity::flag_long("help", Provenance::default()));
    auth.children_filled = true;
    tool.subcommands.push(auth);
    tool.children_filled = true;
    let mut app = App::new("tool".into(), tool);
    app.glyphs = crate::glyphs::UNICODE;
    app
}

fn detail(app: &mut App) -> String {
    app.ensure_rows_fresh();
    let area = layout::compute(AREA, app.focus).detail.unwrap();
    let mut term = Terminal::new(TestBackend::new(AREA.width, AREA.height)).unwrap();
    term.draw(|f| render(f, area, app)).unwrap();
    let buf = term.backend().buffer();
    (area.top() + 1..area.bottom() - 1)
        .map(|y| {
            (area.left() + 1..area.right() - 1)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn select(app: &mut App, name: &str) {
    app.ensure_rows_fresh();
    let index = app.rows().iter().position(|row| row.name == name).unwrap();
    app.select_index(index);
}

#[test]
fn preview_follows_the_tree_without_repeating_descendants_or_truncating_summaries() {
    let mut app = example();
    let root = detail(&mut app);
    assert!(root.contains("COMMANDS (1)"));
    assert!(!root.contains("auth"));
    select(&mut app, "auth");
    let open = detail(&mut app);
    let words = open.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        words.contains(
            "login Authenticate with the service using a named profile or an access token"
        ),
        "{open}"
    );
    assert!(open.find("USAGE").unwrap() < open.find("COMMANDS").unwrap());
    assert!(open.find("login").unwrap() < open.find("FLAGS").unwrap());
    app.expand_selected();
    assert!(!detail(&mut app).contains("login"));
    select(&mut app, "login");
    assert!(!detail(&mut app).contains("COMMANDS"));
    assert_eq!(app.detail_commands_y.get(), None);
}

#[test]
fn a_scrolled_heading_click_and_key_toggle_only_that_commands_page() {
    let mut app = example();
    select(&mut app, "auth");
    let mut auth = app.selected_node().unwrap().clone();
    auth.subcommands
        .extend((0..30).map(|i| CommandNode::new(format!("child-{i}"), Provenance::default())));
    app.splice_filled_node(&["tool".into(), "auth".into()], auth);
    detail(&mut app);
    app.detail_scroll_down();
    let screen = detail(&mut app);
    let regions = layout::compute(AREA, app.focus);
    let pane = regions.detail.unwrap();
    let line = screen
        .lines()
        .position(|line| line.contains("COMMANDS"))
        .unwrap();
    let click = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        row: pane.y + 1 + line as u16,
        column: pane.x + 5,
        modifiers: KeyModifiers::NONE,
    };
    event::handle_mouse(&mut app, click, &regions);
    assert!(!detail(&mut app).contains("login"));
    select(&mut app, "tool");
    assert!(!detail(&mut app).contains("auth"));
    select(&mut app, "auth");
    assert!(!detail(&mut app).contains("login"));
    event::handle_key(
        &mut app,
        KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE),
    );
    app.expand_selected();
    assert!(detail(&mut app).contains("login"));
    assert!(app.rows().iter().any(|row| row.name == "login"));
}
