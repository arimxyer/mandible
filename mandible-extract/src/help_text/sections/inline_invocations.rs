//! Headed inline command rows repeat the probed invocation before each name.
//! Read their column gap before their words. See S-282.

use super::*;
use std::borrow::Cow;
use std::collections::HashMap;

struct Row<'a> {
    name: &'a str,
    usage: &'a str,
    description: &'a str,
}

fn placeholder(word: &str) -> bool {
    let inner = word
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix('>'))
        .or_else(|| word.strip_prefix('[')?.strip_suffix(']'));
    inner.is_some_and(|s| {
        s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    })
}

fn row_tail<'a>(line: &'a str, invocation: &str) -> Option<Row<'a>> {
    let after = line.trim_start().strip_prefix(invocation)?;
    if !after.starts_with(char::is_whitespace) {
        return None;
    }
    let tail = after.trim_start();
    let gap = find_multi_space_gap(tail)?;
    let spec = tail.get(..gap)?.trim_end();
    let description = tail.get(gap..)?.trim();
    let mut words = spec.split_whitespace();
    let name = words.next()?;
    if description.is_empty() || !is_command_name_shaped(name) || !words.all(placeholder) {
        return None;
    }
    let usage = line.trim().strip_suffix(description)?.trim_end();
    Some(Row {
        name,
        usage,
        description,
    })
}

fn table_rows<'a>(
    lines: &[&'a str],
    heading: usize,
    invocation: &str,
) -> Option<Vec<(usize, Row<'a>)>> {
    let first = (heading + 1..lines.len()).find(|&i| !lines[i].trim().is_empty())?;
    let baseline = leading_whitespace(lines[first]);
    if baseline == 0 {
        return None;
    }
    let mut rows = Vec::new();
    for (i, line) in lines.iter().enumerate().skip(first) {
        if line.trim().is_empty() {
            continue;
        }
        let indent = leading_whitespace(line);
        if indent < baseline {
            break;
        }
        if indent == baseline {
            rows.push((i, row_tail(line, invocation)?));
        }
    }
    (!rows.is_empty()).then_some(rows)
}

pub(super) fn normalize<'a>(
    raw: &'a str,
    tool_name: Option<&str>,
    words: &[String],
    profile: Option<&FrameworkProfile>,
) -> Option<(String, HashMap<&'a str, Vec<Text>>)> {
    let name = tool_name?;
    if !raw.lines().any(|line| {
        line.starts_with(char::is_whitespace) && starts_with_tool_name(line.trim_start(), name)
    }) {
        return None;
    }
    let invocation = if words.is_empty() {
        Cow::Borrowed(name)
    } else {
        let mut full = String::with_capacity(
            name.len() + words.iter().map(|word| word.len() + 1).sum::<usize>(),
        );
        full.push_str(name);
        for word in words {
            full.push(' ');
            full.push_str(word);
        }
        Cow::Owned(full)
    };
    let lines: Vec<&str> = raw.lines().collect();
    let mut replacements = Vec::new();
    let mut synopsis = None;
    for (at, line) in lines.iter().enumerate() {
        if leading_whitespace(line) != 0
            || !is_recognized_command_heading(line.trim(), profile)
            || is_ignorable_heading(line.trim())
            || profile.is_some_and(|p| {
                heading_matches_markers(&line.to_lowercase(), p.non_command_heading_markers)
            })
        {
            continue;
        }
        let Some(rows) = table_rows(&lines, at, &invocation) else {
            continue;
        };
        if replacements.is_empty() {
            synopsis = (0..at).rev().find(|&i| {
                let line = lines[i];
                leading_whitespace(line) == 0
                    && (line.trim() == invocation.as_ref()
                        || looks_like_unlabeled_synopsis_line(line.trim(), &invocation))
            });
        }
        replacements.extend(rows);
    }
    if replacements.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(raw.len());
    let mut usages: HashMap<&str, Vec<Text>> = HashMap::with_capacity(replacements.len());
    let mut replacements = replacements.into_iter().peekable();
    for (at, line) in lines.iter().enumerate() {
        if let Some((_, row)) = replacements.peek().filter(|(i, _)| *i == at) {
            let indent = line.len() - line.trim_start().len();
            out.push_str(line.get(..indent)?);
            out.push_str(row.name);
            out.push_str("  ");
            out.push_str(row.description);
            usages
                .entry(row.name)
                .or_default()
                .push(Text::sanitize(row.usage));
            replacements.next();
        } else {
            if synopsis == Some(at) {
                out.push_str("Usage: ");
            }
            out.push_str(line);
        }
        out.push('\n');
    }
    Some((out, usages))
}
