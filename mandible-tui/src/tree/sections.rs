//! Direct subcommands come first, then documented items in detail page order.

use super::*;

pub(super) fn push(
    node: &CommandNode,
    path: &[String],
    depth: usize,
    ctx: &Ctx,
    out: &mut Vec<TreeRow>,
) {
    let heading = |section, name, default_open, out: &mut Vec<TreeRow>| {
        let key = (path.to_vec(), section);
        let expanded = ctx.headings.get(&key).copied().unwrap_or(default_open);
        out.push(TreeRow {
            kind: RowKind::Heading(section),
            path: key.0,
            depth,
            name,
            display_name: None,
            summary: None,
            has_children: true,
            expanded,
            children_filled: true,
            pending: false,
            unverified: false,
        });
        expanded
    };
    let count = node.subcommands.len();
    if count > 0 && heading(Section::Commands, format!("COMMANDS ({count})"), true, out) {
        for child in children_in_order(node, ctx.sorted) {
            let mut child_path = path.to_vec();
            child_path.push(child.name.clone());
            push_plain(child, child_path, depth + 1, ctx, out);
        }
    }
    for (section, label, items) in crate::render::item_sections(node, ctx.detail_sort) {
        let name = format!("{label} ({})", items.len());
        if heading(Section::Items(section), name, count == 0, out) {
            for (id, entity) in items {
                out.push(TreeRow {
                    kind: RowKind::Item(id),
                    path: path.to_vec(),
                    depth: depth + 1,
                    name: crate::render::item_name(entity),
                    display_name: None,
                    summary: entity.description.as_ref().map(|d| d.single_line()),
                    has_children: false,
                    expanded: false,
                    children_filled: true,
                    pending: false,
                    unverified: false,
                });
            }
        }
    }
}
