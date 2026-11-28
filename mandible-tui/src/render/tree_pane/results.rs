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
                let summary =
                    mandible_core::resolve(&app.root, &row.path).and_then(|node| match row.kind {
                        RowKind::Command => node.summary.as_ref(),
                        RowKind::Item(id) => {
                            crate::render::entity_at(node, id).and_then(|e| e.description.as_ref())
                        }
                        RowKind::Heading(_) => None,
                    });
                if let Some(summary) = summary {
                    spans.push(Span::styled(" ".repeat(column.saturating_sub(used)), muted));
                    spans.push(Span::styled(
                        truncate_to_width_marker(
                            &summary.single_line(),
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
