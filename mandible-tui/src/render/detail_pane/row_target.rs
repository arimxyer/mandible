//! Rows of a page told apart by their place, not their spelling: two rows
//! may carry the same key, and the current match is one of them (spec §10).

use super::LIST_SECTIONS;
use crate::sort::RowId;
use mandible_core::{CommandNode, Entity, FlagKey};

/// The first row, in the tool's own order, that `key` addresses.
pub(crate) fn first_row_with_key(node: &CommandNode, key: &FlagKey) -> Option<RowId> {
    LIST_SECTIONS
        .iter()
        .enumerate()
        .find_map(|(at, (kind, ..))| {
            let i = node.entities_of(*kind).position(|e| e.matches_key(key))?;
            Some((at, i))
        })
}

/// The entity standing at `id` on the page of `node`.
pub(crate) fn entity_at(node: &CommandNode, id: RowId) -> Option<&Entity> {
    let (kind, ..) = LIST_SECTIONS.get(id.0)?;
    node.entities_of(*kind).nth(id.1)
}

/// The spelling drawn on a documented item's row.
pub(crate) fn item_name(entity: &Entity) -> String {
    super::entity_name_spec(entity)
}

type ItemSection<'a> = (usize, &'static str, Vec<(RowId, &'a Entity)>);

/// Documented sections and their rows in the detail page's order.
pub(crate) fn item_sections(
    node: &CommandNode,
    sort: crate::sort::DetailSort,
) -> Vec<ItemSection<'_>> {
    LIST_SECTIONS
        .iter()
        .enumerate()
        .filter_map(|(section, &(kind, label, _))| {
            let entities: Vec<_> = node.entities_of(kind).collect();
            if entities.is_empty() {
                return None;
            }
            let rows = super::plan_section(&entities, kind, sort)
                .into_iter()
                .flat_map(|group| {
                    group
                        .rows
                        .into_iter()
                        .map(move |(i, entity)| ((section, i), entity))
                })
                .collect();
            Some((section, label, rows))
        })
        .collect()
}
