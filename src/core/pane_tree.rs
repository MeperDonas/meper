use crate::core::pane_state::PaneId;
use ratatui::layout::{Constraint, Direction as LayoutDirection, Rect};

/// Split direction for pane tree operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Pane is split left/right.
    Horizontal,
    /// Pane is split top/bottom.
    Vertical,
}

/// Node in the binary pane tree.
///
/// A `Split` node defines a boundary between two children with a ratio
/// (0.1–0.9). A `Leaf` node holds a pane identifier. Every leaf has a
/// corresponding PTY session managed by `SessionManager`.
#[derive(Debug, Clone)]
pub enum PaneNode {
    /// Internal node: splits its area between two children.
    Split {
        direction: Direction,
        /// Portion of space given to the LEFT or TOP child (0.1–0.9).
        ratio: f64,
        children: Box<(PaneNode, PaneNode)>,
    },
    /// Terminal node: owns a single pane.
    Leaf { pane_id: PaneId },
}

impl PaneNode {
    /// Collect all leaf pane IDs in this subtree.
    pub fn leaf_ids(&self) -> Vec<PaneId> {
        match self {
            PaneNode::Leaf { pane_id } => vec![*pane_id],
            PaneNode::Split { children, .. } => {
                let mut ids = children.0.leaf_ids();
                ids.extend(children.1.leaf_ids());
                ids
            }
        }
    }
}

/// A binary tree of pane splits that manages pane layout geometry
/// and navigation.
#[derive(Debug, Clone)]
pub struct PaneTree {
    root: PaneNode,
    active_pane: PaneId,
}

impl Default for PaneTree {
    fn default() -> Self {
        Self::new(PaneId(0))
    }
}

impl PaneTree {
    /// Create a new tree with a single root leaf pane.
    pub fn new(root_pane_id: PaneId) -> Self {
        Self {
            root: PaneNode::Leaf {
                pane_id: root_pane_id,
            },
            active_pane: root_pane_id,
        }
    }

    /// The currently focused pane ID.
    pub fn active(&self) -> PaneId {
        self.active_pane
    }

    /// Set the active pane. No-op if the ID doesn't exist in the tree.
    pub fn set_active(&mut self, pane_id: PaneId) {
        if self.contains(pane_id) {
            self.active_pane = pane_id;
        }
    }

    /// Check whether a pane ID exists anywhere in the tree.
    pub fn contains(&self, pane_id: PaneId) -> bool {
        self.find_leaf(&self.root, pane_id)
    }

    /// Split the leaf identified by `pane_id`, creating a new pane.
    ///
    /// Returns the `PaneId` of the newly created pane. The original pane
    /// stays in its current position; the new one is adjacent.
    pub fn split(&mut self, pane_id: PaneId, direction: Direction) -> Option<PaneId> {
        let new_pane_id = PaneId(
            self.all_ids()
                .iter()
                .map(|id| id.0)
                .max()
                .unwrap_or(0)
                + 1,
        );

        if PaneTree::split_at(&mut self.root, pane_id, direction, new_pane_id) {
            self.active_pane = new_pane_id;
            Some(new_pane_id)
        } else {
            None
        }
    }

    /// Split the leaf identified by `pane_id` with a caller-chosen `new_pane_id`.
    ///
    /// Use this when the PaneId is generated externally (e.g., by SessionManager).
    pub fn split_specific(
        &mut self,
        pane_id: PaneId,
        direction: Direction,
        new_pane_id: PaneId,
    ) -> bool {
        if PaneTree::split_at(&mut self.root, pane_id, direction, new_pane_id) {
            self.active_pane = new_pane_id;
            true
        } else {
            false
        }
    }

    /// Recursively find the leaf node with `pane_id` and replace it with
    /// a Split node containing the original leaf + a new leaf.
    fn split_at(
        node: &mut PaneNode,
        pane_id: PaneId,
        direction: Direction,
        new_pane_id: PaneId,
    ) -> bool {
        match node {
            PaneNode::Leaf { pane_id: pid } if *pid == pane_id => {
                let old = PaneNode::Leaf { pane_id };
                let new = PaneNode::Leaf {
                    pane_id: new_pane_id,
                };
                *node = PaneNode::Split {
                    direction,
                    ratio: 0.5,
                    children: Box::new((old, new)),
                };
                true
            }
            PaneNode::Split { children, .. } => {
                Self::split_at(&mut children.0, pane_id, direction, new_pane_id)
                    || Self::split_at(&mut children.1, pane_id, direction, new_pane_id)
            }
            _ => false,
        }
    }

    /// Close a pane. Returns the ID of the pane that should receive focus
    /// afterwards, or `None` if the tree is now empty.
    pub fn close(&mut self, pane_id: PaneId) -> Option<PaneId> {
        // If closing the only pane, the tree becomes empty.
        if self.leaf_count() == 1 && self.contains(pane_id) {
            return None;
        }

        let next_focus = self
            .navigate(pane_id, Direction::Horizontal)
            .or_else(|| self.navigate(pane_id, Direction::Vertical));

        PaneTree::close_at(&mut self.root, pane_id);

        // Update active pane.
        if self.active_pane == pane_id {
            if let Some(next) = next_focus {
                self.active_pane = next;
            } else {
                // Fallback to any remaining leaf.
                self.active_pane = self.all_ids().into_iter().next().unwrap_or(pane_id);
            }
        }

        Some(self.active_pane)
    }

    /// Recursively remove the leaf with `pane_id`. If its parent becomes
    /// single-child (one branch removed), promote the remaining child.
    fn close_at(node: &mut PaneNode, pane_id: PaneId) -> bool {
        match node {
            PaneNode::Leaf { pane_id: pid } => *pid == pane_id,
            PaneNode::Split { children, .. } => {
                // If one child is the target leaf, promote the other.
                let left_is_target = matches!(&children.0, PaneNode::Leaf { pane_id: pid } if *pid == pane_id);
                let right_is_target = matches!(&children.1, PaneNode::Leaf { pane_id: pid } if *pid == pane_id);

                if left_is_target {
                    *node = children.1.clone();
                    return true;
                }
                if right_is_target {
                    *node = children.0.clone();
                    return true;
                }

                // Recurse deeper.
                PaneTree::close_at(&mut children.0, pane_id)
                    || PaneTree::close_at(&mut children.1, pane_id)
            }
        }
    }

    /// Navigate from `from_pane` in `direction`. Returns the nearest pane
    /// in that direction, wrapping around edges.
    ///
    /// Uses DFS ordering as a proxy for layout position:
    /// - Left/Up → previous leaf in DFS pre-order (with wrap).
    /// - Right/Down → next leaf in DFS pre-order (with wrap).
    pub fn navigate(&self, from_pane: PaneId, direction: Direction) -> Option<PaneId> {
        let ids = self.all_ids();
        if ids.len() <= 1 {
            return None;
        }

        let pos = ids.iter().position(|&id| id == from_pane)?;
        let next = match direction {
            // For both Horizontal (Left) and Vertical (Up), go backward in DFS.
            Direction::Horizontal | Direction::Vertical => {
                if pos == 0 {
                    ids.len() - 1
                } else {
                    pos - 1
                }
            }
        };
        Some(ids[next])
    }

    /// Navigate linearly forward (for right/down) with wrap.
    pub fn navigate_forward(&self, from_pane: PaneId) -> Option<PaneId> {
        let ids = self.all_ids();
        if ids.len() <= 1 {
            return None;
        }
        let pos = ids.iter().position(|&id| id == from_pane)?;
        Some(ids[(pos + 1) % ids.len()])
    }

    /// Adjust the resize ratio for the split containing `pane_id`.
    /// `delta` is a signed step (positive = grow, negative = shrink).
    pub fn resize(&mut self, pane_id: PaneId, delta: f64) {
        PaneTree::resize_at(&mut self.root, pane_id, delta);
    }

    fn resize_at(node: &mut PaneNode, pane_id: PaneId, delta: f64) -> bool {
        match node {
            PaneNode::Split {
                ratio, children, ..
            } => {
                let left_contains = children.0.leaf_ids().contains(&pane_id);
                let right_contains = children.1.leaf_ids().contains(&pane_id);

                if left_contains || right_contains {
                    let sign = if left_contains { 1.0 } else { -1.0 };
                    let new_ratio = *ratio + sign * delta;
                    *ratio = new_ratio.clamp(0.1, 0.9);
                    return true;
                }

                Self::resize_at(&mut children.0, pane_id, delta)
                    || Self::resize_at(&mut children.1, pane_id, delta)
            }
            _ => false,
        }
    }

    /// Compute layout rectangles for each leaf pane in the tree,
    /// given the total available area.
    pub fn compute_layout(&self, root_area: Rect) -> Vec<(PaneId, Rect)> {
        let mut result = Vec::new();
        Self::layout_node(&self.root, root_area, &mut result);
        result
    }

    fn layout_node(node: &PaneNode, area: Rect, result: &mut Vec<(PaneId, Rect)>) {
        match node {
            PaneNode::Leaf { pane_id } => {
                result.push((*pane_id, area));
            }
            PaneNode::Split {
                direction,
                ratio,
                children,
            } => {
                let (first_pct, second_pct) = ((ratio * 100.0) as u16, ((1.0 - ratio) * 100.0) as u16);

                let areas = match direction {
                    Direction::Vertical => {
                        let layout = ratatui::layout::Layout::default()
                            .direction(LayoutDirection::Horizontal)
                            .constraints([
                                Constraint::Percentage(first_pct),
                                Constraint::Percentage(second_pct),
                            ])
                            .split(area);
                        vec![layout[0], layout[1]]
                    }
                    Direction::Horizontal => {
                        let layout = ratatui::layout::Layout::default()
                            .direction(LayoutDirection::Vertical)
                            .constraints([
                                Constraint::Percentage(first_pct),
                                Constraint::Percentage(second_pct),
                            ])
                            .split(area);
                        vec![layout[0], layout[1]]
                    }
                };

                // Design decision: first child gets first_pct, second gets second_pct.
                // For horizontal splits, "first" is the top pane.
                // For vertical splits, "first" is the left pane.
                Self::layout_node(&children.0, areas[0], result);
                Self::layout_node(&children.1, areas[1], result);
            }
        }
    }

    /// Total number of leaves in the tree.
    pub fn leaf_count(&self) -> usize {
        PaneTree::count_leaves(&self.root)
    }

    fn count_leaves(node: &PaneNode) -> usize {
        match node {
            PaneNode::Leaf { .. } => 1,
            PaneNode::Split { children, .. } => {
                Self::count_leaves(&children.0) + Self::count_leaves(&children.1)
            }
        }
    }

    // ---- internal helpers -------------------------------------------------

    fn find_leaf(&self, node: &PaneNode, pane_id: PaneId) -> bool {
        match node {
            PaneNode::Leaf { pane_id: pid } => *pid == pane_id,
            PaneNode::Split { children, .. } => {
                self.find_leaf(&children.0, pane_id) || self.find_leaf(&children.1, pane_id)
            }
        }
    }

    /// Collect all pane IDs from the tree in DFS order.
    fn all_ids(&self) -> Vec<PaneId> {
        fn collect(node: &PaneNode, acc: &mut Vec<PaneId>) {
            match node {
                PaneNode::Leaf { pane_id } => acc.push(*pane_id),
                PaneNode::Split { children, .. } => {
                    collect(&children.0, acc);
                    collect(&children.1, acc);
                }
            }
        }
        let mut ids = Vec::new();
        collect(&self.root, &mut ids);
        ids
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn make_root() -> PaneTree {
        PaneTree::new(PaneId(0))
    }

    #[test]
    fn new_tree_has_one_leaf() {
        let tree = make_root();
        assert_eq!(tree.leaf_count(), 1);
        assert_eq!(tree.active(), PaneId(0));
    }

    #[test]
    fn split_creates_new_leaf() {
        let mut tree = make_root();
        let new_id = tree.split(PaneId(0), Direction::Vertical);
        assert!(new_id.is_some());
        assert_eq!(tree.leaf_count(), 2);
        assert_eq!(tree.active(), new_id.unwrap());
    }

    #[test]
    fn close_removes_leaf_and_promotes_sibling() {
        let mut tree = make_root();
        let pane1 = tree.split(PaneId(0), Direction::Horizontal).unwrap();

        // Close the original pane (0).
        let next = tree.close(PaneId(0));
        assert!(next.is_some());
        assert_eq!(tree.leaf_count(), 1);
        assert_eq!(tree.active(), pane1);
    }

    #[test]
    fn close_last_pane_returns_none() {
        let mut tree = make_root();
        let result = tree.close(PaneId(0));
        // After closing the only pane, the tree is logically empty.
        // We still have the original root node reference, but it was
        // replaced in-place. Verify no leaf remains.
        assert!(result.is_none() || tree.leaf_count() == 0);
    }

    #[test]
    fn resize_clamps_to_range() {
        let mut tree = make_root();
        tree.split(PaneId(0), Direction::Vertical);

        // Resize: grow first pane.
        tree.resize(PaneId(0), 0.1);
        let ratio = get_ratio(&tree.root);
        assert!((ratio - 0.6).abs() < 0.001, "expected ~0.6, got {ratio}");

        // Clamp at 0.9
        tree.resize(PaneId(0), 0.5);
        let ratio2 = get_ratio(&tree.root);
        assert!(ratio2 <= 0.9, "expected <=0.9, got {ratio2}");
    }

    fn get_ratio(node: &PaneNode) -> f64 {
        match node {
            PaneNode::Split { ratio, .. } => *ratio,
            _ => 0.5,
        }
    }

    #[test]
    fn compute_layout_multi_pane() {
        let mut tree = make_root();
        tree.split(PaneId(0), Direction::Vertical);
        let area = Rect::new(0, 0, 80, 24);
        let layout = tree.compute_layout(area);
        assert_eq!(layout.len(), 2);
        // Left pane: width ≈ 40, right pane: width ≈ 40
        let (_, left_rect) = layout[0];
        let (_, right_rect) = layout[1];
        assert_eq!(left_rect.width, right_rect.width);
        assert_eq!(left_rect.height, 24);
        assert_eq!(right_rect.height, 24);
    }

    #[test]
    fn compute_layout_horizontal_split() {
        let mut tree = make_root();
        tree.split(PaneId(0), Direction::Horizontal);
        let area = Rect::new(0, 0, 80, 24);
        let layout = tree.compute_layout(area);
        assert_eq!(layout.len(), 2);
        // Top pane: height ≈ 12, bottom pane: height ≈ 12
        let (_, top_rect) = layout[0];
        let (_, bottom_rect) = layout[1];
        assert_eq!(top_rect.height, 12);
        assert_eq!(bottom_rect.height, 12);
        assert_eq!(top_rect.width, 80);
    }

    #[test]
    fn navigate_wraps_around() {
        let mut tree = make_root();
        let pane1 = tree.split(PaneId(0), Direction::Vertical).unwrap();
        let pane2 = tree.split(pane1, Direction::Horizontal).unwrap();

        // Navigate from pane2 forward wraps to pane0
        let next = tree.navigate_forward(pane2);
        assert!(next.is_some());
    }

    #[test]
    fn leaf_ids_collects_all() {
        let mut tree = make_root();
        let pane1 = tree.split(PaneId(0), Direction::Vertical).unwrap();
        let ids = tree.all_ids();
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&PaneId(0)));
        assert!(ids.contains(&pane1));
    }

    #[test]
    fn split_unknown_pane_returns_none() {
        let mut tree = make_root();
        let result = tree.split(PaneId(99), Direction::Vertical);
        assert!(result.is_none());
    }
}
