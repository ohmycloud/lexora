//! Bounded selection discovery for apps whose focus is a container rather than a text node.

use std::collections::VecDeque;

// Bound work and memory even if an accessibility tree contains cycles or thousands of nodes.
const MAX_NODES: usize = 96;
const MAX_DEPTH: usize = 10;

pub(super) trait SelectionNode: Sized {
    type Selection;

    fn readable(&self) -> bool;
    fn selection(&self) -> Option<Self::Selection>;
    fn children(&self, limit: usize) -> Vec<Self>;
}

pub(super) fn find_selection<N: SelectionNode>(
    root: N,
    within_budget: impl Fn() -> bool,
) -> Option<N::Selection> {
    let mut queue = VecDeque::from([(root, 0)]);
    let mut discovered = 1;
    while let Some((node, depth)) = queue.pop_front() {
        if !within_budget() {
            return None;
        }
        if !node.readable() {
            continue;
        }
        if let Some(selection) = node.selection() {
            return Some(selection);
        }
        if depth < MAX_DEPTH && discovered < MAX_NODES && within_budget() {
            let remaining = MAX_NODES - discovered;
            for child in node.children(remaining).into_iter().take(remaining) {
                queue.push_back((child, depth + 1));
                discovered += 1;
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone)]
    struct Node {
        selected: Option<&'static str>,
        children: Vec<Node>,
        protected: bool,
    }

    impl SelectionNode for Node {
        type Selection = &'static str;

        fn readable(&self) -> bool {
            !self.protected
        }

        fn selection(&self) -> Option<Self::Selection> {
            self.selected
        }

        fn children(&self, limit: usize) -> Vec<Self> {
            self.children.iter().take(limit).cloned().collect()
        }
    }

    impl Node {
        fn selected(text: &'static str) -> Self {
            Self {
                selected: Some(text),
                children: Vec::new(),
                protected: false,
            }
        }

        fn container(children: Vec<Self>) -> Self {
            Self {
                selected: None,
                children,
                protected: false,
            }
        }
    }

    #[test]
    fn finds_selection_below_a_focused_web_container() {
        let book = Node::container(vec![Node::container(vec![Node::selected("common")])]);
        assert_eq!(find_selection(book, || true), Some("common"));
    }

    #[test]
    fn skips_protected_subtrees_and_obeys_the_time_budget() {
        let mut protected = Node::container(vec![Node::selected("private")]);
        protected.protected = true;
        let book = Node::container(vec![protected, Node::selected("public")]);
        assert_eq!(find_selection(book, || true), Some("public"));
        assert_eq!(find_selection(Node::selected("expired"), || false), None);
    }

    #[test]
    fn bounds_deep_and_wide_trees() {
        let mut deep = Node::selected("too deep");
        for _ in 0..=MAX_DEPTH {
            deep = Node::container(vec![deep]);
        }
        assert_eq!(find_selection(deep, || true), None);
        let mut wide = vec![Node::container(Vec::new()); MAX_NODES];
        wide.push(Node::selected("outside budget"));
        assert_eq!(find_selection(Node::container(wide), || true), None);
    }
}
