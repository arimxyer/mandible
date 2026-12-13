//! The collapsible preview of a command's direct children.

use super::*;
use crate::render::tree_pane::UNVERIFIED_BADGE;

/// Push the COMMANDS section and return its absolute heading line.
pub(super) fn push_commands(
    page: Page<'_>,
    node: &CommandNode,
    width: usize,
    app: &App,
    blanks: usize,
    open: bool,
) -> usize {
    open_block(page.lines, blanks);
    let heading = page.lines.len();
    mark(page.items, heading);
    let chevron = if open {
        app.glyphs.chevron_open
    } else {
        app.glyphs.chevron_closed
    };
    let label = format!("{chevron} COMMANDS ({})", node.subcommands.len());
    if app.parsed_wraps() && display_width(&label) > width {
        page.lines.extend(
            wrap_words(&label, width)
                .into_iter()
                .map(|chunk| Line::from(Span::styled(chunk, style::section_rule(app.palette)))),
        );
    } else {
        page.lines.push(heading_line_ruled(
            &label,
            None,
            width,
            app.palette,
            app.glyphs,
        ));
    }
    note_rule(page.rules, page.lines, app.glyphs);
    if !open {
        return heading;
    }

    let children: Vec<_> =
        crate::tree::children_in_order(node, app.sorts.detail != crate::sort::DetailSort::Printed)
            .into_iter()
            .map(|child| {
                let name =
                    defensive_single_line(child.display_name.as_deref().unwrap_or(&child.name));
                (child, name)
            })
            .collect();
    let cap = width * fit::DESC_COLUMN_CAP_PERCENT / 100;
    let description = percentile_width(
        children
            .iter()
            .map(|(_, name)| display_width(name))
            .filter(|head| *head + 2 <= cap),
    ) + 2;
    let head = percentile_width(children.iter().map(|(_, name)| display_width(name)));
    let layout = SectionLayout {
        description,
        indent: 0,
        man: app.parsed_wraps() && !fit::has_room(fit::section_room(width, head)),
        wrap: app.parsed_wraps(),
    };
    for (child, name) in children {
        mark(page.items, page.lines.len());
        push_command_row(page.lines, child, name, width, app, layout);
    }
    heading
}

fn push_command_row(
    lines: &mut Vec<Line<'static>>,
    child: &CommandNode,
    name: String,
    width: usize,
    app: &App,
    layout: SectionLayout,
) {
    let text_width = layout.text_width(width);
    let head_width = display_width(&name);
    let mut summary = child
        .summary
        .as_ref()
        .map_or_else(String::new, |s| s.single_line());
    let unverified = child.discovered_binary.is_some();
    if unverified {
        summary = if summary.is_empty() {
            UNVERIFIED_BADGE.to_string()
        } else {
            format!("{UNVERIFIED_BADGE} {} {summary}", app.glyphs.dot)
        };
    }
    let name_style = style::accent(app.palette);
    let mut badge_left = if unverified {
        UNVERIFIED_BADGE.len()
    } else {
        0
    };
    let column = if layout.man {
        layout.man_column().min(width.saturating_sub(1))
    } else {
        layout.description
    };
    if !layout.man && head_width <= text_width {
        let start = column.max(head_width + 1);
        let mut head = Line::from(Span::styled(name, name_style));
        let first = first_description_line(&summary, text_width, start);
        if let Some((chunk, remainder)) = first {
            head.spans.push(Span::raw(" ".repeat(start - head_width)));
            append_summary(&mut head.spans, chunk, &mut badge_left, app);
            summary = remainder;
        }
        lines.push(head);
    } else {
        let hang = fit::MAN_HEAD_HANG.min(width.saturating_sub(1));
        for (i, chunk) in wrap_hanging(&name, width, hang).into_iter().enumerate() {
            let indent = if i == 0 { 0 } else { hang };
            lines.push(Line::styled(
                format!("{}{chunk}", " ".repeat(indent)),
                name_style,
            ));
        }
    }
    if !summary.is_empty() {
        let indent = " ".repeat(column);
        for chunk in wrap_description(&summary, text_width.saturating_sub(column).max(1)) {
            let mut spans = vec![Span::raw(indent.clone())];
            append_summary(&mut spans, chunk, &mut badge_left, app);
            lines.push(Line::from(spans));
        }
    }
}

fn append_summary(
    spans: &mut Vec<Span<'static>>,
    mut chunk: String,
    badge_left: &mut usize,
    app: &App,
) {
    // Only the ASCII badge gets the warning color, even if it wraps.
    if *badge_left > 0 {
        let end = (*badge_left).min(chunk.len());
        *badge_left -= end;
        let rest = chunk.split_off(end);
        spans.push(Span::styled(chunk, style::warning(app.palette)));
        chunk = rest;
    }
    if !chunk.is_empty() {
        spans.push(Span::raw(chunk));
    }
}
