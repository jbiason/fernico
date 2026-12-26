//! The category report: the balance of each category over some months, as a tree.

use std::{cmp::Reverse, collections::BTreeMap};

use crate::{
    category::{level_key, Category},
    Cents, Entry,
};

/// What is under a category: its name as first written, and its balances.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Node {
    name: String,
    /// Everything in the category and below it.
    balance: Cents,
    /// The entries placed in the category itself, if there are any.
    direct: Option<Cents>,
    /// By lowercase name.
    children: BTreeMap<String, Node>,
}

impl Node {
    /// The children and their keys, largest balance first whatever its sign, then by name.
    fn sorted_children(&self) -> Vec<(&String, &Node)> {
        let mut children: Vec<_> = self.children.iter().collect();
        children.sort_by_key(|(_, child)| Reverse(child.balance.abs()));
        children
    }
}

/// The balance of each category over a period.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// The top of the tree; its `direct` balance is the entries without a category.
    root: Node,
}

/// What a line of the report is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowKind {
    /// A category. `key` identifies it, whatever the month or the spelling.
    Category {
        key: String,
        name: String,
        has_children: bool,
    },
    /// The entries placed directly in a category that also has subcategories.
    NoSubcategory,
    /// The entries without a category.
    Uncategorized,
}

/// A line of the report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportRow {
    /// 0 for the top categories.
    pub depth: usize,
    pub kind: RowKind,
    pub balance: Cents,
}

impl ReportRow {
    pub fn label(&self) -> &str {
        match &self.kind {
            RowKind::Category { name, .. } => name,
            RowKind::NoSubcategory => "(no subcategory)",
            RowKind::Uncategorized => "(uncategorized)",
        }
    }
}

impl Report {
    pub(crate) fn new<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> Self {
        let mut report = Self::default();
        for entry in entries {
            let value = entry.signed();
            let mut node = &mut report.root;
            node.balance += value;
            for level in entry.category.iter().flat_map(Category::levels) {
                node = node.children.entry(level_key(level)).or_default();
                if node.name.is_empty() {
                    node.name = level.clone();
                }
                node.balance += value;
            }
            *node.direct.get_or_insert_with(Cents::empty) += value;
        }
        report
    }

    /// Whether there were no entries at all.
    pub fn is_empty(&self) -> bool {
        self.root.children.is_empty() && self.root.direct.is_none()
    }

    /// The balance of every entry: how much the balance changed over the period.
    pub fn total(&self) -> Cents {
        self.root.balance
    }

    /// The lines of the tree, leaving out what is under the categories whose key is `collapsed`.
    ///
    /// The categories of each level go from the largest balance to the smallest, whatever the
    /// sign. The entries without a category or subcategory come after them.
    pub fn rows(&self, collapsed: impl Fn(&str) -> bool) -> Vec<ReportRow> {
        let mut rows = Vec::new();
        push_children(&self.root, 0, "", &collapsed, &mut rows);
        if let Some(balance) = self.root.direct {
            rows.push(ReportRow {
                depth: 0,
                kind: RowKind::Uncategorized,
                balance,
            });
        }
        rows
    }

    /// The balance of the entries placed directly in each category, with its path, in the
    /// order of [`Report::rows`] except that a category comes before its subcategories. Entries
    /// without a category come last, with an empty path. The balances add up to [`Report::total`].
    pub fn direct_balances(&self) -> Vec<(String, Cents)> {
        fn push(node: &Node, path: &str, out: &mut Vec<(String, Cents)>) {
            for (_, child) in node.sorted_children() {
                let path = join(path, &child.name);
                if let Some(balance) = child.direct {
                    out.push((path.clone(), balance));
                }
                push(child, &path, out);
            }
        }
        let mut out = Vec::new();
        push(&self.root, "", &mut out);
        out.extend(self.root.direct.map(|balance| (String::new(), balance)));
        out
    }
}

fn join(path: &str, level: &str) -> String {
    if path.is_empty() {
        level.to_string()
    } else {
        format!("{path}/{level}")
    }
}

fn push_children(
    node: &Node,
    depth: usize,
    path: &str,
    collapsed: &impl Fn(&str) -> bool,
    rows: &mut Vec<ReportRow>,
) {
    for (name, child) in node.sorted_children() {
        let key = join(path, name);
        let has_children = !child.children.is_empty();
        rows.push(ReportRow {
            depth,
            kind: RowKind::Category {
                key: key.clone(),
                name: child.name.clone(),
                has_children,
            },
            balance: child.balance,
        });
        if !has_children || collapsed(&key) {
            continue;
        }
        push_children(child, depth + 1, &key, collapsed, rows);
        if let Some(balance) = child.direct {
            rows.push(ReportRow {
                depth: depth + 1,
                kind: RowKind::NoSubcategory,
                balance,
            });
        }
    }
}
