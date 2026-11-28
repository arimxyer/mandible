//! Tree and result borders report the viewport, independent of selection.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use mandible_core::{CommandNode, Provenance};
use mandible_tui::{
    app::{App, Focus},
    glyphs, layout, render,
};
use ratatui::{backend::TestBackend, layout::Rect, Terminal};

fn app() -> App {
    let mut root = CommandNode::new("tool", Provenance::default());
    root.children_filled = true;
    root.subcommands = (0..60)
        .map(|i| {
            let mut child = CommandNode::new(format!("command-{i:02}"), Provenance::default());
            child.children_filled = true;
            child
        })
        .collect();
    App::new("tool".into(), root)
}

fn draw(app: &App, width: u16, height: u16) -> ratatui::buffer::Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| render::render(frame, app)).unwrap();
    terminal.backend().buffer().clone()
}

#[test]
fn left_markers_follow_tree_and_results_at_top_middle_and_bottom() {
    for results in [false, true] {
        for ascii in [false, true] {
            for width in [30, 50, 110] {
                let mut app = app();
                app.glyphs = if ascii {
                    glyphs::ASCII
                } else {
                    glyphs::UNICODE
                };
                if results {
                    app.focus_search();
                    for c in "command".chars() {
                        app.search_input_char(c);
                    }
                    app.flush_search_index();
                    app.ensure_rows_fresh();
                    assert!(app.showing_results());
                }
                app.focus = Focus::Tree;
                let rect = layout::compute(Rect::new(0, 0, width, 16), app.focus)
                    .tree
                    .unwrap();
                app.tree_viewport = usize::from(rect.height - 2);
                let max = app.rows().len() - app.tree_viewport;
                for (scroll, up, down) in
                    [(0, false, true), (3, true, true), (usize::MAX, true, false)]
                {
                    app.tree_scroll = scroll;
                    let buffer = draw(&app, width, 16);
                    let x = rect.right() - 3;
                    let top = buffer[(x, rect.y)].symbol();
                    let bottom = buffer[(x, rect.bottom() - 1)].symbol();
                    let up_glyph = app.glyphs.more_up;
                    let down_glyph = app.glyphs.more_down;
                    assert_eq!(
                        top == up_glyph,
                        up,
                        "results={results}, width={width}, scroll={scroll}, max={max}"
                    );
                    assert_eq!(
                        bottom == down_glyph,
                        down,
                        "results={results}, width={width}, scroll={scroll}"
                    );
                    assert_eq!(
                        buffer[(x, rect.y)].style(),
                        buffer[(rect.x, rect.y)].style()
                    );
                    assert_eq!(
                        buffer[(x, rect.bottom() - 1)].style(),
                        buffer[(rect.x, rect.bottom() - 1)].style()
                    );
                    assert_eq!(
                        app.selected, 0,
                        "scrolling must not require a moved selection"
                    );
                }
            }
        }
    }
}

#[test]
fn wheel_markers_remain_when_selection_is_above_the_viewport() {
    let mut app = app();
    let regions = layout::compute(Rect::new(0, 0, 110, 16), app.focus);
    let rect = regions.tree.unwrap();
    app.tree_viewport = usize::from(rect.height - 2);
    let mouse = MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column: rect.x + 3,
        row: rect.y + 2,
        modifiers: KeyModifiers::NONE,
    };
    mandible_tui::event::handle_mouse(&mut app, mouse, &regions);
    app.follow_selection();
    assert_eq!(app.tree_scroll, 3);
    let buffer = draw(&app, 110, 16);
    let x = rect.right() - 3;
    assert_eq!(buffer[(x, rect.y)].symbol(), "▲");
    assert_eq!(buffer[(x, rect.bottom() - 1)].symbol(), "▼");
}

#[test]
fn disabled_mouse_ignores_wheel_but_keeps_keyboard_navigation() {
    let mut app = app();
    let config = mandible_core::config::parse("[ui]\nmouse = false\n");
    app.apply_config(&config.config);
    let regions = layout::compute(Rect::new(0, 0, 110, 16), app.focus);
    app.tree_viewport = 10;
    let mouse = MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column: 10,
        row: 8,
        modifiers: KeyModifiers::NONE,
    };
    mandible_tui::event::handle_mouse(&mut app, mouse, &regions);
    assert_eq!(
        app.tree_scroll, 0,
        "disabled mouse must ignore injected wheel input"
    );
    mandible_tui::event::handle_key(&mut app, KeyEvent::from(KeyCode::Down));
    assert_eq!(app.selected, 1);
}
