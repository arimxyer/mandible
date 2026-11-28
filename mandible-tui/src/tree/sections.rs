//! Collapsible sections use the detail page's item order.

use super::*;

pub(super) fn push(
    node: &CommandNode,
    path: &[String],
    depth: usize,
    ctx: &Ctx,
    out: &mut Vec<TreeRow>,
) {
    for (section, label, items) in crate::render::item_sections(node, ctx.detail_sort) {
        let expanded = ctx
            .headings
            .get(&(path.to_vec(), section))
            .copied()
            .unwrap_or(node.subcommands.is_empty());
        let heading = TreeRow {
            kind: RowKind::Heading(section),
            path: path.to_vec(),
            depth,
            name: format!("{label} ({})", items.len()),
            display_name: None,
            summary: None,
            has_children: true,
            expanded,
            children_filled: true,
            pending: false,
            unverified: false,
        };
        out.push(heading);
        if expanded {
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
