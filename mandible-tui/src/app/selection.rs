//! Selection identity includes the item within the owning command.

use super::*;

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

    /// Keep the expanded row in view and reveal as many children as fit below it.
    pub(super) fn show_expansion(&mut self) {
        if self.tree_viewport == 0 || self.tree_wheel_anchor.is_some() {
            return;
        }
        let selected = &self.rows[self.selected];
        if matches!(selected.kind, RowKind::Heading(Section::Items(_))) {
            return;
        }
        let depth = selected.depth;
        let shown = self.rows[self.selected + 1..]
            .iter()
            .take(self.tree_viewport - 1)
            .take_while(|row| row.depth > depth)
            .count();
        let first = (self.selected + 1 + shown).saturating_sub(self.tree_viewport);
        self.tree_scroll = self.tree_scroll.max(first);
    }

    pub(super) fn expand_ancestors(&mut self, path: &[String]) {
        for depth in 1..path.len() {
            let parent = path[..depth].to_vec();
            self.expanded.insert(parent.clone());
            self.headings.remove(&(parent, Section::Commands));
        }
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
        let was = self.selected_target();
        let fill = match row.kind {
            RowKind::Command => self.toggle_expand_path(&row.path),
            RowKind::Heading(section) => {
                self.headings.insert((row.path, section), !row.expanded);
                self.mark_dirty();
                None
            }
            RowKind::Item(_) => return None,
        };
        if row.expanded
            && index < self.selected
            && self.rows[index + 1..=self.selected]
                .iter()
                .all(|r| r.depth > row.depth)
        {
            self.selected = index;
        }
        self.ensure_rows_fresh();
        self.settle_selection(was);
        fill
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
            RowKind::Item((section, _)) => RowKind::Heading(Section::Items(section)),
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
