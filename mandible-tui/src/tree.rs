//! Visible command, section, and item rows, cached between structural changes.

use crate::probes::Probes;
use mandible_core::CommandNode;
use std::collections::{HashMap, HashSet};

mod sections;
pub(crate) type HeadingState = HashMap<(Vec<String>, Section), bool>;

/// A command's children and its documented items have independent folds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    /// Direct subcommands, in tree order.
    Commands,
    /// A list section on the command's detail page.
    Items(usize),
}

/// A row's address within its owning command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowKind {
    /// The command's complete page.
    Command,
    /// A collapsible section.
    Heading(Section),
    /// One documented item, identified in source order.
    Item(crate::sort::RowId),
}

/// One visible row in the tree pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow {
    /// The target within `path`.
    pub kind: RowKind,
    /// This row's full name path from the root (spec §4.3 `NodeRef`
    /// convention: includes the root's own name).
    pub path: Vec<String>,
    /// Indentation depth; the root is depth 0.
    pub depth: usize,
    /// The node's own name (not sanitized via `Text` — see
    /// [`crate::sanitize::defensive_single_line`], applied at render time
    /// as a belt-and-braces measure since the IR types `name` as a plain
    /// `String`, not `Text`). Always the bare invocation word — `path` is
    /// built from this, never from `display_name`.
    pub name: String,
    /// The row's own source spelling when it differs from `name` — `ar`'s
    /// `r[ab][f][u]` row (spec §4.5, docs/design.md §16) — for display
    /// only. The tree pane shows this instead of `name` when present;
    /// every probe, path, and lookup still addresses the node by `name`.
    pub display_name: Option<String>,
    /// A single-line summary preview, already collapsed via
    /// `Text::single_line`, if the node has one.
    pub summary: Option<String>,
    /// True if this row has content to expand.
    pub has_children: bool,
    /// True if this row is currently showing its children.
    pub expanded: bool,
    /// True if the node's own children are known-complete (vs. still
    /// needing lazy extraction on expand — spec §5.2 step 3).
    pub children_filled: bool,
    /// True if a lazy fill (spec §5.2 step 3) is currently in flight for
    /// this node, so the tree pane can render a subtle spinner/placeholder
    /// row instead of a static chevron (spec §9 "designed degraded
    /// states").
    pub pending: bool,
    /// True when this node was found by the `<parent>-<sub>` PATH
    /// convention rather than documented by its parent's own help text
    /// (spec §5.4) — [`mandible_core::CommandNode::discovered_binary`]. The
    /// row says so (spec §9.2): the command is a guess made from a
    /// filename, and every other row on screen is not.
    pub unverified: bool,
}

/// Flatten `root` into visible rows.
pub fn flatten(
    root: &CommandNode,
    expanded: &HashSet<Vec<String>>,
    pending: &Probes,
    sorted: bool,
    headings: &HeadingState,
    detail_sort: crate::sort::DetailSort,
) -> Vec<TreeRow> {
    let mut out = Vec::new();
    let root_path = vec![root.name.clone()];
    let ctx = Ctx {
        expanded,
        pending,
        sorted,
        headings,
        detail_sort,
    };
    push_plain(root, root_path, 0, &ctx, &mut out);
    out
}

/// What a walk of the tree reads besides the node it is on.
struct Ctx<'a> {
    expanded: &'a HashSet<Vec<String>>,
    pending: &'a Probes,
    sorted: bool,
    headings: &'a HeadingState,
    detail_sort: crate::sort::DetailSort,
}

/// The subcommands of `node` in the order the pane lists them: the tool's
/// own, or by name ignoring case, ties keeping the tool's order.
pub(crate) fn children_in_order(node: &CommandNode, sorted: bool) -> Vec<&CommandNode> {
    let mut kids: Vec<&CommandNode> = node.subcommands.iter().collect();
    if sorted {
        kids.sort_by_cached_key(|c| c.name.to_lowercase());
    }
    kids
}

fn make_row(
    node: &CommandNode,
    path: Vec<String>,
    depth: usize,
    expanded: bool,
    pending: bool,
) -> TreeRow {
    TreeRow {
        kind: RowKind::Command,
        path,
        depth,
        name: node.name.clone(),
        display_name: node.display_name.clone(),
        summary: node.summary.as_ref().map(|t| t.single_line()),
        has_children: !node.subcommands.is_empty() || !node.entities.is_empty(),
        expanded,
        children_filled: node.children_filled,
        pending,
        unverified: node.discovered_binary.is_some(),
    }
}

fn push_plain(
    node: &CommandNode,
    path: Vec<String>,
    depth: usize,
    ctx: &Ctx,
    out: &mut Vec<TreeRow>,
) {
    let is_expanded = ctx.expanded.contains(&path);
    let is_pending = ctx.pending.in_flight(&path);
    out.push(make_row(node, path.clone(), depth, is_expanded, is_pending));
    if is_expanded {
        sections::push(node, &path, depth + 1, ctx, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandible_core::{Provenance, Source, Text};

    fn node(name: &str, children: Vec<CommandNode>) -> CommandNode {
        let mut n = CommandNode::new(name, Provenance::single(Source::HelpText));
        n.subcommands = children;
        n
    }

    fn tree() -> CommandNode {
        node(
            "git",
            vec![
                node("add", vec![]),
                {
                    let mut rebase = node("rebase", vec![node("--onto-helper", vec![])]);
                    rebase.summary = Some(Text::sanitize("Reapply commits on top of another base"));
                    rebase
                },
                node("stash", vec![]),
            ],
        )
    }

    #[test]
    fn root_collapsed_shows_only_root() {
        let root = tree();
        let rows = flatten(
            &root,
            &HashSet::new(),
            &Probes::new(0),
            false,
            &HeadingState::new(),
            crate::sort::DetailSort::Printed,
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "git");
        assert!(rows[0].has_children);
        assert!(!rows[0].expanded);
    }

    #[test]
    fn expanding_root_shows_direct_children_only() {
        let root = tree();
        let mut expanded = HashSet::new();
        expanded.insert(vec!["git".to_string()]);
        let rows = flatten(
            &root,
            &expanded,
            &Probes::new(0),
            false,
            &HeadingState::new(),
            crate::sort::DetailSort::Printed,
        );
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[1].name, "COMMANDS (3)");
        assert_eq!(rows[2].name, "add");
        assert_eq!(rows[2].depth, 2);
        assert_eq!(rows[3].name, "rebase");
        assert!(!rows[3].expanded);
    }

    #[test]
    fn nested_expansion() {
        let root = tree();
        let mut expanded = HashSet::new();
        expanded.insert(vec!["git".to_string()]);
        expanded.insert(vec!["git".to_string(), "rebase".to_string()]);
        let rows = flatten(
            &root,
            &expanded,
            &Probes::new(0),
            false,
            &HeadingState::new(),
            crate::sort::DetailSort::Printed,
        );
        assert_eq!(rows[4].name, "COMMANDS (1)");
        assert_eq!(rows[5].name, "--onto-helper");
        assert_eq!(rows[5].depth, 4);
        assert_eq!(rows[5].path, ["git", "rebase", "--onto-helper"]);
    }
}
