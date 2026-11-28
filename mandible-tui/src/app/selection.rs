//! Selection identity includes the item within the owning command.

use super::*;
use crate::tree::RowKind;

pub(super) type RowTarget = (Vec<String>, RowKind);

impl App {
    /// The exact selected row, independent of its visible index.
    pub(crate) fn selected_target(&self) -> Option<RowTarget> {
        let row = self.selected_row()?;
        Some((row.path.clone(), row.kind))
    }

    /// The documented item selected in the left pane.
    pub(crate) fn selected_entity(&self) -> Option<&mandible_core::Entity> {
        let RowKind::Item(id) = self.selected_row()?.kind else {
            return None;
        };
        crate::render::entity_at(self.selected_node()?, id)
    }

    pub(super) fn sync_row_target(&mut self) {
        if let Some(entity) = self.selected_entity() {
            let key = entity.key();
            let id = match self.selected_row().map(|r| r.kind) {
                Some(RowKind::Item(id)) => Some(id),
                _ => None,
            };
            self.selected_flag = key;
            self.selected_flag_row = id;
        }
    }

    /// A stationary navigation key preserves the detail pane's place.
    pub(super) fn settle_selection(&mut self, was: Option<RowTarget>) {
        if self.selected_target() != was {
            self.selected_flag = None;
            self.selected_flag_row = None;
            self.reset_detail_scroll();
            self.sync_row_target();
        }
        self.follow_selection();
    }

    #[cfg(test)]
    pub(crate) fn select_item_for_test(&mut self, id: crate::sort::RowId) {
        let mut row = self.selected_row().expect("command row").clone();
        row.kind = RowKind::Item(id);
        row.has_children = false;
        row.children_filled = true;
        self.rows.push(row);
        self.select_index(self.rows.len() - 1);
    }
}
