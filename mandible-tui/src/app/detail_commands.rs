//! Session folds for the command preview, independent of the tree folds.

use super::*;

impl App {
    /// Whether this command's direct children appear in its detail page.
    pub(crate) fn detail_commands_open(&self) -> bool {
        let Some(path) = self.detail_commands_path() else {
            return false;
        };
        self.detail_commands_overrides
            .get(path)
            .copied()
            .unwrap_or_else(|| {
                self.showing_results()
                    || !self.expanded.contains(path)
                    || self.headings.iter().any(|((owner, section), open)| {
                        owner == path && *section == Section::Commands && !open
                    })
            })
    }

    /// Toggle only a parsed command page that has direct children.
    pub(crate) fn toggle_detail_commands(&mut self) {
        self.ensure_rows_fresh();
        let Some(path) = self.detail_commands_path().cloned() else {
            return;
        };
        let open = !self.detail_commands_open();
        self.detail_commands_overrides.insert(path, open);
        self.leave_flag_target();
        self.detail_scroll = self.clamped_detail_scroll();
        self.reflow_anchor.borrow_mut().take();
        self.detail_commands_y.set(None);
    }

    fn detail_commands_path(&self) -> Option<&Vec<String>> {
        let row = self.selected_row()?;
        if matches!(row.kind, RowKind::Item(_)) || self.raw_mode {
            return None;
        }
        let node = self.selected_node()?;
        (!node.same_as_ancestor && node.unparsed.is_empty() && !node.subcommands.is_empty())
            .then_some(&row.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandible_core::{Entity, Provenance, Text};

    fn tree() -> CommandNode {
        let mut root = CommandNode::new("tool", Provenance::default());
        let mut parent = CommandNode::new("parent", Provenance::default());
        parent
            .subcommands
            .push(CommandNode::new("leaf", Provenance::default()));
        root.subcommands.push(parent);
        root.entities
            .push(Entity::flag_long("verbose", Provenance::default()));
        root
    }

    fn select(app: &mut App, path: &[&str], kind: RowKind) {
        let path: Vec<String> = path.iter().map(|s| (*s).into()).collect();
        let index = app
            .rows()
            .iter()
            .position(|row| row.path == path && row.kind == kind)
            .unwrap();
        app.select_index(index);
    }

    #[test]
    fn default_tracks_command_and_heading_folds_not_the_viewport() {
        let mut app = App::new("tool".into(), tree());
        assert!(!app.detail_commands_open());
        app.tree_scroll = 100;
        assert!(!app.detail_commands_open());
        app.collapse_or_jump_to_parent();
        assert!(app.detail_commands_open());
        app.expand_selected();
        app.ensure_rows_fresh();
        assert!(!app.detail_commands_open());
        select(&mut app, &["tool"], RowKind::Heading(Section::Commands));
        app.collapse_or_jump_to_parent();
        assert!(app.detail_commands_open());
        app.expand_selected();
        app.ensure_rows_fresh();
        assert!(!app.detail_commands_open());
    }

    #[test]
    fn explicit_folds_are_per_path_and_survive_tree_changes_and_reload() {
        let mut app = App::new("tool".into(), tree());
        app.toggle_detail_commands();
        assert!(app.detail_commands_open());
        app.collapse_or_jump_to_parent();
        assert!(app.detail_commands_open());
        app.expand_selected();
        app.ensure_rows_fresh();
        assert!(app.detail_commands_open());
        select(&mut app, &["tool", "parent"], RowKind::Command);
        assert!(app.detail_commands_open());
        app.toggle_detail_commands();
        app.expand_selected();
        app.ensure_rows_fresh();
        assert!(!app.detail_commands_open());
        select(&mut app, &["tool"], RowKind::Command);
        assert!(app.detail_commands_open());
        app.reload(tree());
        assert!(app.detail_commands_open());
        select(&mut app, &["tool", "parent"], RowKind::Command);
        assert!(!app.detail_commands_open());
    }

    #[test]
    fn results_open_the_preview_unless_the_command_has_an_override() {
        let mut app = App::new("tool".into(), tree());
        app.focus_search();
        app.search_input_char('t');
        app.ensure_rows_fresh();
        select(&mut app, &["tool"], RowKind::Command);
        assert!(app.showing_results());
        assert!(app.detail_commands_open());
        app.toggle_detail_commands();
        assert!(!app.detail_commands_open());
        app.cancel_search();
        assert!(!app.detail_commands_open());
        app.collapse_or_jump_to_parent();
        assert!(!app.detail_commands_open());
    }

    #[test]
    fn non_command_pages_never_change_the_preview_override() {
        let mut app = App::new("tool".into(), tree());
        app.raw_mode = true;
        app.toggle_detail_commands();
        assert!(!app.detail_commands_open());
        app.raw_mode = false;
        assert!(!app.detail_commands_open());
        for degraded in [false, true] {
            let mut root = tree();
            if degraded {
                root.unparsed.push(Text::sanitize("raw help"));
            } else {
                root.same_as_ancestor = true;
            }
            app.reload(root);
            app.toggle_detail_commands();
            assert!(!app.detail_commands_open());
        }
        app.reload(tree());
        app.select_item_for_test((1, 0));
        assert!(matches!(app.selected_row().unwrap().kind, RowKind::Item(_)));
        app.toggle_detail_commands();
        assert!(!app.detail_commands_open());
        select(&mut app, &["tool"], RowKind::Command);
        assert!(!app.detail_commands_open());
        select(&mut app, &["tool", "parent"], RowKind::Command);
        app.expand_selected();
        app.ensure_rows_fresh();
        select(&mut app, &["tool", "parent", "leaf"], RowKind::Command);
        app.toggle_detail_commands();
        assert!(!app.detail_commands_open());
    }

    #[test]
    fn toggle_keeps_the_shown_scroll_and_drops_stale_reflow_placement() {
        let mut app = App::new("tool".into(), tree());
        app.set_detail_extent(100, 20);
        app.detail_scroll = 10;
        app.place_detail_scroll(25);
        app.toggle_detail_commands();
        assert_eq!(app.detail_scroll, 25);
        app.set_detail_extent(30, 20);
        assert_eq!(app.clamped_detail_scroll(), 10);
    }
}
