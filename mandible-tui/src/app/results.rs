//! Search results and the return to an exact tree row.

use super::*;
use selection::RowTarget;

use std::collections::VecDeque;

type MatchingRows = HashMap<mandible_core::FlagKey, VecDeque<crate::sort::RowId>>;

fn matching_rows(
    node: &CommandNode,
    query: &str,
    wide: bool,
    sort: crate::sort::DetailSort,
) -> MatchingRows {
    let mut rows = MatchingRows::new();
    for (_, _, items) in crate::render::item_sections(node, sort) {
        for (id, entity) in items {
            if mandible_search::entity_matches(entity, query, wide) {
                if let Some(key) = entity.key() {
                    rows.entry(key).or_default().push_back(id);
                }
            }
        }
    }
    rows
}
impl App {
    /// Whether the left pane currently shows search results.
    pub fn showing_results(&self) -> bool {
        self.active_filter().is_some()
    }

    pub(super) fn tree_rows(&self) -> Vec<TreeRow> {
        flatten(
            &self.root,
            &self.expanded,
            &self.probes,
            self.sorts.tree,
            &self.headings,
            self.sorts.detail,
        )
    }

    pub(super) fn result_rows(&mut self, hits: &[NodeRef]) -> Vec<TreeRow> {
        let mut targets: HashMap<&Vec<String>, MatchingRows> = HashMap::new();
        let rows: Vec<_> = hits
            .iter()
            .filter_map(|hit| {
                let path = hit_path(hit);
                let node = resolve(&self.root, path)?;
                let (kind, name, display_name) = match hit {
                    NodeRef::Command(_) => (
                        RowKind::Command,
                        node.name.clone(),
                        node.display_name.clone(),
                    ),
                    NodeRef::Flag { key, .. } => {
                        let by_key = targets.entry(path).or_insert_with(|| {
                            matching_rows(
                                node,
                                &self.search_query,
                                self.search_mode == SearchMode::Wide,
                                self.sorts.detail,
                            )
                        });
                        let id = by_key.get_mut(key)?.pop_front()?;
                        let entity = crate::render::entity_at(node, id)?;
                        (RowKind::Item(id), crate::render::item_name(entity), None)
                    }
                };
                Some(TreeRow {
                    kind,
                    path: path.clone(),
                    depth: 0,
                    name,
                    display_name,
                    summary: None,
                    has_children: false,
                    expanded: false,
                    children_filled: true,
                    pending: false,
                    unverified: false,
                })
            })
            .collect();
        self.result_columns = rows.iter().fold((0, 0), |(path, name), row| {
            let context = self.result_context(row);
            (
                path.max(crate::sanitize::display_width(&context)),
                name.max(crate::sanitize::display_width(
                    row.display_name.as_deref().unwrap_or(&row.name),
                )),
            )
        });
        rows
    }

    /// The command context column excludes a command hit's own name.
    pub(crate) fn result_context(&self, row: &TreeRow) -> String {
        let end = row
            .path
            .len()
            .saturating_sub(usize::from(row.kind == RowKind::Command));
        row.path[..end].join(" ")
    }

    pub(super) fn order_results_by_tree(&self, hits: &mut [NodeRef]) {
        let order = crate::search_rank::display_order(&self.root, self.sorts.tree);
        let mut pages = crate::search_rank::PagePositions::new(self.sorts.detail);
        hits.sort_by_key(|hit| {
            (
                order
                    .get(hit_path(hit))
                    .map_or(usize::MAX, |pos| match hit {
                        NodeRef::Command(_) => pos.command,
                        NodeRef::Flag { .. } => pos.items,
                    }),
                pages.of(&self.root, hit),
            )
        });
    }

    pub(super) fn jump_to_first_match(&mut self, hits: Option<&[NodeRef]>) {
        let top = self
            .active_filter()
            .and_then(|query| Some((query.to_string(), hits?.first()?.clone())));
        if top == self.flag_target_source {
            return;
        }
        self.flag_target_source = top;
        if self.keep_jump || hits.is_none() {
            return;
        }
        self.selected = 0;
        self.selected_flag = None;
        self.selected_flag_row = None;
        self.reset_detail_scroll();
        self.sync_row_target();
    }

    /// `/` preserves the tree cursor until a result is accepted.
    pub fn focus_search(&mut self) {
        if !self.results_active {
            self.pre_search_target = self.selected_target();
            self.pre_search_view = (self.tree_scroll, self.tree_wheel_anchor);
            self.results_active = true;
            self.results_tree_order = false;
            self.flag_target_source = None;
            self.tree_scroll = 0;
            self.tree_wheel_anchor = None;
            self.mark_dirty();
        }
        self.focus = Focus::Search;
    }

    /// A character changes the result list, without changing focus.
    pub fn search_input_char(&mut self, c: char) {
        self.search_query.push(c);
        self.search_index.set_query(&self.search_query);
        self.mark_dirty();
    }

    /// An empty box shows the saved tree cursor again.
    pub fn search_backspace(&mut self) {
        self.search_query.pop();
        self.search_index.set_query(&self.search_query);
        self.mark_dirty();
        if self.search_query.is_empty() {
            self.ensure_rows_fresh();
            self.restore_target(self.pre_search_target.clone());
            (self.tree_scroll, self.tree_wheel_anchor) = self.pre_search_view;
        }
    }

    /// Enter in the box hands the chosen result to the list.
    pub fn accept_search(&mut self) {
        self.ensure_rows_fresh();
        self.focus = Focus::Tree;
    }

    /// Esc cancels search and restores the tree cursor and viewport.
    pub fn cancel_search(&mut self) {
        let was = self.selected_target();
        self.results_active = false;
        self.search_query.clear();
        self.search_index.set_query("");
        self.flag_target_source = None;
        self.no_match = false;
        self.focus = Focus::Tree;
        self.mark_dirty();
        self.ensure_rows_fresh();
        let back = self.pre_search_target.take();
        self.restore_target(back);
        self.settle_selection(was);
        (self.tree_scroll, self.tree_wheel_anchor) = self.pre_search_view;
    }

    /// Esc outside search clears retained page marks without moving the cursor.
    pub fn clear_filter(&mut self) {
        if self.results_active {
            self.cancel_search();
        } else if !self.search_query.is_empty() {
            self.search_query.clear();
            self.search_index.set_query("");
            self.leave_flag_target();
            self.set_hit_marks(HitMarks::default());
        }
    }

    fn reveal_target(&mut self, target: &RowTarget) {
        let (path, kind) = target;
        self.expand_ancestors(path);
        if let RowKind::Item((section, _)) = kind {
            self.expanded.insert(path.clone());
            self.headings
                .insert((path.clone(), Section::Items(*section)), true);
        }
    }

    /// Enter in the search box: reveal the selected result's tree row, as
    /// Enter on the result does. With no match it only leaves the box.
    pub fn accept_in_box(&mut self) {
        self.ensure_rows_fresh();
        if self.no_match {
            self.accept_search();
        } else {
            self.accept_result();
        }
    }

    /// Enter on a result reveals its row; a later Enter can print it.
    pub fn accept_result(&mut self) {
        self.ensure_rows_fresh();
        if self.no_match {
            return;
        }
        let Some(target) = self.selected_target() else {
            return;
        };
        self.focus = Focus::Tree;
        self.reveal_target(&target);
        self.results_active = false;
        self.flag_target_source = None;
        self.tree_scroll = self.pre_search_view.0;
        self.tree_wheel_anchor = None;
        self.mark_dirty();
        self.ensure_rows_fresh();
        self.restore_target(Some(target));
        self.pre_search_target = None;
    }

    pub(super) fn sort_results(&mut self) {
        let target = self.selected_target();
        self.results_tree_order = !self.results_tree_order;
        self.keep_jump = true;
        self.mark_dirty();
        self.ensure_rows_fresh();
        self.keep_jump = false;
        self.restore_target(target);
    }
}
