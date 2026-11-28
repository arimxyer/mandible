//! One documented item and its recorded metadata.

use super::*;

pub(super) fn render(frame: &mut Frame, inner: Rect, app: &App, entity: &Entity) {
    let lines = build_lines(entity, inner.width as usize, app);
    app.set_page_matches(std::rc::Rc::default());
    app.set_detail_hextent(0, inner.width as usize);
    app.set_detail_extent(lines.len(), inner.height as usize);
    draw_page(
        frame,
        inner,
        app,
        (&lines, &[]),
        app.clamped_detail_scroll(),
    );
}

fn field(lines: &mut Vec<Line<'static>>, label: &str, value: &str, width: usize, app: &App) {
    if value.is_empty() {
        return;
    }
    lines.push(Line::default());
    lines.push(Line::styled(
        label.to_string(),
        style::muted(app.palette).add_modifier(ratatui::style::Modifier::BOLD),
    ));
    let value = defensive_single_line(value);
    lines.extend(marked_lines(
        &value,
        wrap_description(&value, width),
        Style::default(),
        app,
    ));
}

fn marked_lines(text: &str, wrapped: Vec<String>, style: Style, app: &App) -> Vec<Line<'static>> {
    let mut lines: Vec<_> = wrapped
        .into_iter()
        .map(|s| Line::styled(s, style))
        .collect();
    search_marks::underline_wrapped(&mut lines, text, &app.hit_marks().query);
    lines
}

fn build_lines(entity: &Entity, width: usize, app: &App) -> Vec<Line<'static>> {
    let bold = ratatui::style::Modifier::BOLD;
    let name = entity_name_spec(entity);
    let mut lines = marked_lines(
        &name,
        wrap_words(&name, width),
        style::accent(app.palette).add_modifier(bold),
        app,
    );
    if let Some(description) = &entity.description {
        lines.push(Line::default());
        lines.extend(marked_lines(
            description.as_str(),
            wrap_description(description.as_str(), width),
            Style::default(),
            app,
        ));
    }
    let forms = entity
        .spellings
        .iter()
        .chain(entity.range().map(|range| &range.end))
        .flat_map(mandible_search::spelling_forms)
        .collect::<Vec<_>>()
        .join(", ");
    field(&mut lines, "FORMS", &forms, width, app);
    if let Some(value) = entity.value_text() {
        field(&mut lines, "VALUE", &value, width, app);
    } else if entity.kind == EntityKind::Flag && entity.value_kind == mandible_core::ValueKind::None
    {
        field(&mut lines, "VALUE", "none (a switch)", width, app);
    }
    if !entity.choices.is_empty() {
        let choices = entity
            .choices
            .iter()
            .map(|choice| match &choice.description {
                Some(description) => format!("{}: {}", choice.name, description.as_str()),
                None => choice.name.clone(),
            })
            .collect::<Vec<_>>()
            .join("; ");
        field(&mut lines, "VALUES", &choices, width, app);
    }
    if let Some(default) = &entity.default {
        field(&mut lines, "DEFAULT", default.as_str(), width, app);
    }
    if let Some(env) = &entity.env_var {
        field(&mut lines, "ENV", env, width, app);
    }
    if entity.required {
        field(&mut lines, "REQUIRED", "yes", width, app);
    }
    if entity.repeatable {
        field(&mut lines, "REPEATABLE", "yes", width, app);
    }
    if let Some(reason) = &entity.deprecated {
        field(
            &mut lines,
            "DEPRECATED",
            if reason.as_str().is_empty() {
                "yes"
            } else {
                reason.as_str()
            },
            width,
            app,
        );
    }
    if let Some(group) = &entity.group {
        field(&mut lines, "GROUP", group, width, app);
    }
    let sources = entity
        .provenance
        .sources
        .iter()
        .map(mandible_core::Source::label)
        .collect::<Vec<_>>()
        .join(", ");
    field(&mut lines, "SOURCE", &sources, width, app);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandible_core::{Provenance, Source, Text};
    use ratatui::{backend::TestBackend, Terminal};

    #[test]
    fn long_search_words_stay_underlined_across_wrapped_lines() {
        let mut root = CommandNode::new("tool", Provenance::default());
        let mut item = Entity::flag_long("output", Provenance::default());
        item.description = Some(Text::sanitize("résolutionrésolution"));
        root.entities.push(item);
        let mut app = App::new("tool".into(), root);
        app.focus_search();
        app.cycle_search_mode();
        for c in "résolution".chars() {
            app.search_input_char(c);
        }
        app.flush_search_index();
        app.ensure_rows_fresh();
        let mut terminal = Terminal::new(TestBackend::new(6, 30)).unwrap();
        terminal
            .draw(|f| render(f, f.area(), &app, &app.root.entities[0]))
            .unwrap();
        let buf = terminal.backend().buffer();
        for y in 3..7 {
            for x in 0..6 {
                let cell = &buf[(x, y)];
                if cell.symbol() != " " {
                    assert!(
                        cell.modifier.contains(ratatui::style::Modifier::UNDERLINED),
                        "unmarked {} at {x},{y}",
                        cell.symbol()
                    );
                }
            }
        }
    }

    #[test]
    fn active_search_underlines_every_word_in_single_item_fields() {
        let mut root = CommandNode::new("tool", Provenance::default());
        let mut item = Entity::flag_long("tone-tone", Provenance::default());
        item.description = Some(Text::sanitize("Tone blue tone BLUE."));
        item.value_name = Some("BLUE".into());
        item.value_kind = mandible_core::ValueKind::Required;
        item.default = Some(Text::sanitize("blue"));
        item.env_var = Some("TONE_BLUE".into());
        item.choices.push(mandible_core::Choice {
            name: "blue".into(),
            description: Some(Text::sanitize("Tone blue")),
        });
        root.entities.push(item);
        let mut app = App::new("tool".into(), root);
        app.focus_search();
        app.cycle_search_mode();
        for c in "tone blue".chars() {
            app.search_input_char(c);
        }
        app.flush_search_index();
        app.ensure_rows_fresh();
        let entity = &app.root.entities[0];
        let mut terminal = Terminal::new(TestBackend::new(80, 40)).unwrap();
        terminal
            .draw(|f| render(f, f.area(), &app, entity))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let mut occurrences = 0;
        for y in 0..40 {
            let text: String = (0..80).map(|x| buffer[(x, y)].symbol()).collect();
            for i in mandible_search::substring_indices(&text, "tone blue") {
                occurrences += 1;
                assert!(
                    buffer[(i as u16, y)]
                        .modifier
                        .contains(ratatui::style::Modifier::UNDERLINED),
                    "unmarked match in {text}"
                );
            }
        }
        assert!(occurrences > 40);
        app.cancel_search();
        terminal
            .draw(|f| render(f, f.area(), &app, &app.root.entities[0]))
            .unwrap();
        assert!(terminal
            .backend()
            .buffer()
            .content
            .iter()
            .all(|c| !c.modifier.contains(ratatui::style::Modifier::UNDERLINED)));
    }

    #[test]
    fn item_row_renders_its_own_metadata_and_breadcrumb() {
        let mut root = CommandNode::new("tool", Provenance::single(Source::HelpText));
        let mut item = Entity::new(EntityKind::Flag, Provenance::single(Source::HelpText));
        item.spellings.push(Spelling::long("color"));
        item.spellings[0].negation = Some(Negation::NoPrefix);
        item.description = Some(Text::sanitize("Choose terminal colors."));
        item.default = Some(Text::sanitize("auto"));
        item.env_var = Some("COLOR".into());
        item.required = true;
        item.repeatable = true;
        root.entities.push(item);
        let mut app = App::new("tool".into(), root);
        app.select_item_for_test((1, 0));
        assert_eq!(app.selection_command().as_deref(), Some("tool --color"));
        let mut terminal = Terminal::new(TestBackend::new(70, 34)).expect("backend");
        terminal
            .draw(|frame| super::super::render(frame, frame.area(), &app))
            .expect("draw");
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        for expected in [
            "tool › --[no-]color",
            "Choose terminal colors.",
            "FORMS",
            "--no-color",
            "none (a switch)",
            "DEFAULT",
            "auto",
            "ENV",
            "COLOR",
            "REQUIRED",
            "REPEATABLE",
            "SOURCE",
        ] {
            assert!(text.contains(expected), "missing {expected}");
        }
    }

    #[test]
    fn forms_include_the_documented_far_end_of_a_range() {
        let app = App::new(
            "tool".into(),
            CommandNode::new("tool", Provenance::default()),
        );
        let mut item = Entity::flag_short('0', Provenance::default());
        item.set_range(mandible_core::SpellingRange {
            start: Spelling::short('0'),
            end: Spelling::short('9'),
        })
        .unwrap();
        let lines = build_lines(&item, 60, &app);
        assert!(lines.iter().any(|line| line
            .spans
            .iter()
            .map(|s| s.content.as_ref())
            .collect::<String>()
            == "-0, -9"));
    }
}
