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

    pub(super) fn expand_heading(&mut self) {
        let Some((path, RowKind::Heading(section))) = self.selected_target() else {
            return;
        };
        self.headings.insert((path, section), true);
        self.mark_dirty();
    }

    /// Toggle a chevron without confusing its command and heading rows.
    pub fn toggle_expand_row(&mut self, index: usize) -> Option<Vec<String>> {
        let row = self.rows.get(index)?.clone();
        match row.kind {
            RowKind::Command => self.toggle_expand_path(&row.path),
            RowKind::Heading(section) => {
                let target = self.selected_target();
                self.headings.insert((row.path, section), !row.expanded);
                self.mark_dirty();
                self.ensure_rows_fresh();
                self.restore_target(target);
                None
            }
            RowKind::Item(_) => None,
        }
    }

    pub(super) fn restore_target(&mut self, target: Option<RowTarget>) {
        if let Some((path, kind)) = target {
            let exact = self
                .rows
                .iter()
                .position(|r| r.path == path && r.kind == kind);
            let command = || {
                self.rows
                    .iter()
                    .position(|r| r.path == path && r.kind == RowKind::Command)
            };
            if let Some(index) = exact.or_else(command) {
                self.selected = index;
                self.sync_row_target();
            }
        }
        self.follow_selection();
    }

    pub(super) fn navigate_item_parent(&mut self) -> bool {
        let Some((path, kind)) = self.selected_target() else {
            return false;
        };
        let was = Some((path.clone(), kind));
        let parent = match kind {
            RowKind::Command => return false,
            RowKind::Heading(section) => {
                if self.selected_row().is_some_and(|r| r.expanded) {
                    self.headings.insert((path.clone(), section), false);
                    self.mark_dirty();
                    self.ensure_rows_fresh();
                    RowKind::Heading(section)
                } else {
                    RowKind::Command
                }
            }
            RowKind::Item((section, _)) => RowKind::Heading(section),
        };
        self.restore_target(Some((path, parent)));
        self.settle_selection(was);
        true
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
