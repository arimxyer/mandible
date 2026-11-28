//! Flat result columns give names priority over paths and summaries.

use super::*;
use crate::tree::RowKind;
use ratatui::style::Modifier;
use unicode_width::UnicodeWidthChar;

fn left_cut(text: &str, width: usize, marker: &str) -> String {
    if display_width(text) <= width {
        return text.to_string();
    }
    let room = width.saturating_sub(display_width(marker));
    if width < display_width(marker) {
        return String::new();
    }
    let tail: String = text
        .chars()
        .rev()
        .scan(0, |used, c| {
            *used += c.width().unwrap_or(0);
            (*used <= room).then_some(c)
        })
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{marker}{tail}")
}

pub(super) fn visible_lines(
    app: &App,
    rows: &[TreeRow],
    window: (usize, usize),
    width: usize,
) -> Vec<Line<'static>> {
    let name_width = app.result_columns.1.min(width);
    let path_width = app
        .result_columns
        .0
        .min(width.saturating_sub(name_width + 2));
    let path_slot = if path_width > 0 { path_width + 2 } else { 0 };
    let summary_column = path_slot + name_width + 2;
    rows.iter()
        .enumerate()
        .skip(window.0)
        .take(window.1)
        .map(|(i, row)| {
            let selected = i == app.selected;
            let muted = if selected {
                style::bar_text(app.palette)
            } else {
                style::muted(app.palette)
            };
            let name_style = if selected {
                style::bar_name(app.palette)
            } else if row.kind == RowKind::Command {
                Style::default().add_modifier(Modifier::BOLD)
            } else {
                style::accent(app.palette)
            };
            let mut spans = Vec::new();
            if path_width > 0 {
                let path = defensive_single_line(&app.result_context(row));
                let path = left_cut(&path, path_width, app.glyphs.ellipsis);
                let matched = mandible_search::substring_indices(&path, &app.search_query);
                spans.extend(styled_name_spans(&path, &matched, muted));
                spans.push(Span::styled(
                    " ".repeat(path_slot.saturating_sub(display_width(&path))),
                    muted,
                ));
            }
            let name = defensive_single_line(row.display_name.as_deref().unwrap_or(&row.name));
            let name = truncate_to_width_marker(
                &name,
                width.saturating_sub(path_slot),
                app.glyphs.ellipsis,
            );
            let matched = mandible_search::substring_indices(&name, &app.search_query);
            spans.extend(styled_name_spans(&name, &matched, name_style));
            let used = path_slot + display_width(&name);
            let column = summary_column.max(used + 2);
            if fit::has_room(width.saturating_sub(column)) {
                let context =
                    mandible_core::resolve(&app.root, &row.path).and_then(|node| match row.kind {
                        RowKind::Command => {
                            mandible_search::command_match_tag(node, &app.search_query)
                                .or_else(|| node.summary.as_ref().map(|s| s.single_line()))
                        }
                        RowKind::Item(id) => {
                            crate::render::entity_at(node, id).and_then(|entity| {
                                mandible_search::entity_match_tag(entity, &app.search_query)
                                    .or_else(|| {
                                        entity.description.as_ref().map(|s| s.single_line())
                                    })
                            })
                        }
                        RowKind::Heading(_) => None,
                    });
                if let Some(context) = context {
                    spans.push(Span::styled(" ".repeat(column.saturating_sub(used)), muted));
                    spans.push(Span::styled(
                        truncate_to_width_marker(
                            &defensive_single_line(&context),
                            width.saturating_sub(column),
                            app.glyphs.ellipsis,
                        ),
                        muted,
                    ));
                }
            }
            let mut line = Line::from(spans);
            if selected {
                fill_bar(&mut line, width, app.palette);
            }
            line
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandible_core::{Choice, CommandNode, Entity, Provenance, Text};
    use ratatui::{backend::TestBackend, widgets::Paragraph, Terminal};

    fn render_result(root: CommandNode, query: &str, width: u16) -> String {
        let mut app = App::new("tool".into(), root);
        app.focus_search();
        app.cycle_search_mode();
        for c in query.chars() {
            app.search_input_char(c);
        }
        app.flush_search_index();
        app.ensure_rows_fresh();
        let lines = visible_lines(&app, app.rows(), (0, app.rows().len()), width as usize);
        let mut terminal = Terminal::new(TestBackend::new(width, 4)).unwrap();
        terminal
            .draw(|f| f.render_widget(Paragraph::new(lines.clone()), f.area()))
            .unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect()
    }

    #[test]
    fn metadata_only_results_explain_the_matching_field_with_names_first() {
        for (query, tag) in [
            ("TOOL_OUTPUT", "env TOOL_OUTPUT"),
            ("10", "default 10"),
            ("zstd", "choice zstd"),
        ] {
            let mut root = CommandNode::new("tool", Provenance::default());
            let mut item = Entity::flag_long("output", Provenance::default());
            item.description = Some(Text::sanitize("Write data"));
            item.env_var = Some("TOOL_OUTPUT".into());
            item.default = Some(Text::sanitize("10"));
            item.choices.push(Choice {
                name: "zstd".into(),
                description: None,
            });
            root.entities.push(item);
            let text = render_result(root.clone(), query, 80);
            assert!(text.contains(tag), "missing {tag}: {text}");
            assert!(render_result(root, query, 8).contains("--output"));
        }
    }

    #[test]
    fn command_description_results_explain_the_match() {
        let mut root = CommandNode::new("tool", Provenance::default());
        root.summary = Some(Text::sanitize("A command"));
        root.description = Some(Text::sanitize("Compress archives"));
        let text = render_result(root, "archives", 80);
        assert!(text.contains("in description"), "{text}");
    }
}
