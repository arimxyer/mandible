//! Searchable fields shared by the index and result explanations.

use mandible_core::{CommandNode, Entity, EntityKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    Name,
    Summary,
    Value,
    Choice,
    Description,
    Default,
    Env,
    Group,
    Required,
    Repeatable,
    Deprecated,
    Source,
    Usage,
    Example,
    Unparsed,
}

impl Field {
    fn tag(self, text: &str) -> String {
        match self {
            Self::Description => "in description".into(),
            Self::Usage => "in usage".into(),
            Self::Example => "in example".into(),
            Self::Unparsed => "in page text".into(),
            Self::Value => format!("value {text}"),
            Self::Choice => format!("choice {text}"),
            Self::Default => format!("default {text}"),
            Self::Env => format!("env {text}"),
            Self::Group => format!("group {text}"),
            Self::Source => format!("source {text}"),
            Self::Deprecated if text != "deprecated" => format!("deprecated {text}"),
            Self::Name | Self::Summary | Self::Required | Self::Repeatable | Self::Deprecated => {
                text.into()
            }
        }
    }
}

pub(crate) fn command_fields(node: &CommandNode, mut visit: impl FnMut(Field, &str)) {
    visit(Field::Name, &node.name);
    for alias in &node.aliases {
        visit(Field::Name, alias);
    }
    if let Some(summary) = &node.summary {
        visit(Field::Summary, summary.as_str());
    }
    if let Some(description) = &node.description {
        visit(Field::Description, description.as_str());
    }
    for usage in &node.usage {
        visit(Field::Usage, usage.as_str());
    }
    for example in &node.examples {
        visit(Field::Example, example.text.as_str());
    }
    for text in &node.unparsed {
        visit(Field::Unparsed, text.as_str());
    }
}

pub(crate) fn entity_fields(entity: &Entity, wide: bool, mut visit: impl FnMut(Field, &str)) {
    for form in crate::entity_forms(entity) {
        visit(Field::Name, &form);
    }
    if !wide {
        return;
    }
    if let Some(value) = &entity.value_name {
        visit(Field::Value, value);
    }
    if let Some(value) = entity.value_text() {
        visit(Field::Value, &value);
    } else if entity.kind == EntityKind::Flag && entity.value_kind == mandible_core::ValueKind::None
    {
        visit(Field::Value, "none (a switch)");
    }
    for choice in &entity.choices {
        visit(Field::Choice, &choice.name);
        if let Some(description) = &choice.description {
            visit(Field::Choice, description.as_str());
        }
    }
    for (field, text) in [
        (
            Field::Summary,
            entity.description.as_ref().map(|text| text.as_str()),
        ),
        (
            Field::Default,
            entity.default.as_ref().map(|text| text.as_str()),
        ),
        (Field::Env, entity.env_var.as_deref()),
        (Field::Group, entity.group.as_deref()),
    ] {
        if let Some(text) = text {
            visit(field, text);
        }
    }
    if entity.required {
        visit(Field::Required, "required yes");
    }
    if entity.repeatable {
        visit(Field::Repeatable, "repeatable yes");
    }
    if let Some(reason) = &entity.deprecated {
        visit(Field::Deprecated, "deprecated");
        visit(
            Field::Deprecated,
            if reason.as_str().is_empty() {
                "yes"
            } else {
                reason.as_str()
            },
        );
    }
    for source in &entity.provenance.sources {
        visit(Field::Source, &source.label());
    }
}

fn match_tag(query: &str, mut fields: impl FnMut(&mut dyn FnMut(Field, &str))) -> Option<String> {
    let query = query.to_lowercase();
    let mut words: Vec<&str> = query.split_whitespace().collect();
    fields(&mut |field, text| {
        if matches!(field, Field::Name | Field::Summary) {
            let text = text.to_lowercase();
            words.retain(|word| !text.contains(word));
        }
    });
    if words.is_empty() {
        return None;
    }
    let mut tag = None;
    fields(&mut |field, text| {
        if tag.is_none() && !matches!(field, Field::Name | Field::Summary) {
            let lower = text.to_lowercase();
            if words.iter().any(|word| lower.contains(word)) {
                tag = Some(field.tag(text));
            }
        }
    });
    tag
}

/// A field that explains query words absent from the item's names and summary.
pub fn entity_match_tag(entity: &Entity, query: &str) -> Option<String> {
    match_tag(query, |visit| entity_fields(entity, true, visit))
}

/// A field that explains query words absent from the command's names and summary.
pub fn command_match_tag(node: &CommandNode, query: &str) -> Option<String> {
    match_tag(query, |visit| command_fields(node, visit))
}
