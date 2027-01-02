//! Flow definitions — the data model behind the visual editor.
//!
//! A flow is a directed graph: trigger nodes start an execution, step nodes
//! act on documents, conditions and approvals choose a branch, and edges
//! define the order. The frontend's visual editor produces exactly this
//! structure as JSON, so the same definition supports the graphical,
//! textual, and semantic representations required of workflows.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use strata_common::{Actor, Trustee};
use uuid::Uuid;

use crate::config::NodeConfig;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FlowId(pub Uuid);

impl FlowId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for FlowId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for FlowId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowDefinition {
    pub id: FlowId,
    pub name: String,
    /// Department or team the flow belongs to. Says nothing about rights,
    /// see [`FlowAccess`].
    pub owner: String,
    pub nodes: Vec<FlowNode>,
    pub edges: Vec<FlowEdge>,
}

impl FlowDefinition {
    pub fn node(&self, id: &str) -> Option<&FlowNode> {
        self.nodes.iter().find(|node| node.id == id)
    }

    /// The nodes to visit after `node`, in definition order. A node that
    /// chose a `branch` is only followed along edges with that label.
    pub fn after<'a>(
        &'a self,
        node: &'a str,
        branch: Option<&'a str>,
    ) -> impl DoubleEndedIterator<Item = &'a str> {
        self.edges
            .iter()
            .filter(move |edge| edge.from == node)
            .filter(move |edge| branch.is_none() || edge.branch.as_deref() == branch)
            .map(|edge| edge.to.as_str())
    }

    /// Whether the graph holds together. Applies to everything stored, so
    /// the engine never meets dangling references.
    pub fn check_structure(&self) -> Result<(), String> {
        let mut seen = HashSet::new();
        for node in &self.nodes {
            if node.id.trim().is_empty() {
                return Err("node ids must not be empty".into());
            }
            if !seen.insert(node.id.as_str()) {
                return Err(format!("duplicate node id {:?}", node.id));
            }
        }
        if !self.nodes.iter().any(|n| n.kind == NodeKind::Trigger) {
            return Err("a flow needs at least one trigger node".into());
        }
        for edge in &self.edges {
            for end in [&edge.from, &edge.to] {
                if !seen.contains(end.as_str()) {
                    return Err(format!("edge references unknown node {end:?}"));
                }
            }
        }
        Ok(())
    }

    /// Everything that keeps this flow from being run: what
    /// [`Self::check_structure`] finds, and settings that make no sense.
    pub fn problems(&self) -> Vec<String> {
        if let Err(problem) = self.check_structure() {
            return vec![problem];
        }
        let mut problems = Vec::new();
        if self.name.trim().is_empty() {
            problems.push("a flow needs a name".into());
        }
        for node in &self.nodes {
            if let Err(problem) = NodeConfig::of(node) {
                problems.push(format!("node {:?}: {problem}", node.id));
            }
        }
        for edge in &self.edges {
            let kind_of = |id| self.node(id).map(|node| node.kind);
            if kind_of(&edge.to) == Some(NodeKind::Trigger) {
                problems.push(format!("nothing can lead to trigger {:?}", edge.to));
            }
            let branches = kind_of(&edge.from).map_or(&[][..], NodeKind::branches);
            let fits = match &edge.branch {
                None => branches.is_empty(),
                Some(branch) => branches.contains(&branch.as_str()),
            };
            if !fits {
                problems.push(format!(
                    "the edge from {:?} to {:?} needs {}",
                    edge.from,
                    edge.to,
                    match branches {
                        [] => "no branch".to_owned(),
                        _ => format!("the branch {}", branches.join(" or ")),
                    }
                ));
            }
        }
        if let Some(node) = self.endless_loop() {
            problems.push(format!(
                "the flow goes round in circles at {node:?} without asking anybody"
            ));
        }
        problems
    }

    /// A node that can be reached from itself without an approval in
    /// between. With one, somebody decides on every round.
    fn endless_loop(&self) -> Option<&str> {
        let automatic = |id: &&str| {
            self.node(id)
                .is_some_and(|node| node.kind != NodeKind::Approval)
        };
        // Take away nodes that lead nowhere until only circles are left.
        let mut left: HashMap<&str, HashSet<&str>> = self
            .nodes
            .iter()
            .map(|node| node.id.as_str())
            .filter(automatic)
            .map(|id| (id, self.after(id, None).filter(automatic).collect()))
            .collect();
        loop {
            let ends: Vec<&str> = left
                .iter()
                .filter(|(_, next)| next.iter().all(|id| !left.contains_key(id)))
                .map(|(id, _)| *id)
                .collect();
            if ends.is_empty() {
                return left.into_keys().min();
            }
            for id in ends {
                left.remove(id);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowNode {
    pub id: String,
    pub kind: NodeKind,
    /// What exactly the node does, see [`NodeConfig`].
    #[serde(default)]
    pub config: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    /// Starts an execution (document filed, schedule fired, ...).
    Trigger,
    /// Performs an action (move, set metadata, ...).
    Step,
    /// Routes to different branches based on a condition.
    Condition,
    /// Waits until somebody approves or rejects.
    Approval,
}

impl NodeKind {
    /// The labels on edges leaving such a node.
    pub fn branches(self) -> &'static [&'static str] {
        match self {
            NodeKind::Trigger | NodeKind::Step => &[],
            NodeKind::Condition => &["true", "false"],
            NodeKind::Approval => &["approved", "rejected"],
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            NodeKind::Trigger => "trigger",
            NodeKind::Step => "step",
            NodeKind::Condition => "condition",
            NodeKind::Approval => "approval",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowEdge {
    pub from: String,
    pub to: String,
    /// The outcome this edge is for, where the node before it has several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

/// What somebody may do with a flow. Each level includes the one before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlowLevel {
    /// See it and start it by hand.
    Run,
    /// Change it, switch it on and off, and decide who has access.
    Edit,
}

/// Who may run and edit a flow (WORKFLOW-03). Deny by default, like the
/// access lists of folders.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FlowAccess {
    pub run: Vec<Trustee>,
    pub edit: Vec<Trustee>,
}

impl FlowAccess {
    pub fn level(&self, actor: &Actor) -> Option<FlowLevel> {
        [(FlowLevel::Edit, &self.edit), (FlowLevel::Run, &self.run)]
            .into_iter()
            .find(|(_, trustees)| actor.matches_any(trustees, false))
            .map(|(level, _)| level)
    }

    pub fn trustees(&self) -> impl Iterator<Item = &Trustee> {
        self.run.iter().chain(&self.edit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn flow(nodes: serde_json::Value, edges: serde_json::Value) -> FlowDefinition {
        serde_json::from_value(json!({
            "id": Uuid::nil(), "name": "Invoices", "owner": "accounting",
            "nodes": nodes, "edges": edges
        }))
        .unwrap()
    }

    fn approval_flow() -> FlowDefinition {
        flow(
            json!([
                { "id": "filed", "kind": "trigger", "config": { "source": "filed" } },
                { "id": "ask", "kind": "approval",
                  "config": { "assignees": [{ "user": "nora" }] } },
                { "id": "mark", "kind": "step",
                  "config": { "action": "set_metadata", "values": { "ok": "no" } } }
            ]),
            json!([
                { "from": "filed", "to": "ask" },
                { "from": "ask", "to": "mark", "branch": "rejected" }
            ]),
        )
    }

    #[test]
    fn flow_definition_roundtrips_through_json() {
        let flow = approval_flow();
        let json = serde_json::to_string(&flow).unwrap();
        assert_eq!(serde_json::from_str::<FlowDefinition>(&json).unwrap(), flow);
    }

    #[test]
    fn validation_accepts_a_well_formed_flow() {
        assert_eq!(approval_flow().problems(), [""; 0]);
    }

    #[test]
    fn validation_rejects_structural_defects() {
        let mut no_trigger = approval_flow();
        no_trigger.nodes.remove(0);
        no_trigger.edges.clear();
        assert!(no_trigger.problems()[0].contains("trigger"));

        let mut dangling = approval_flow();
        dangling.edges[0].to = "nowhere".into();
        assert!(dangling.problems()[0].contains("nowhere"));

        let mut duplicate = approval_flow();
        duplicate.nodes[1].id = "filed".into();
        assert!(duplicate.problems()[0].contains("duplicate"));
    }

    #[test]
    fn branches_must_match_the_node_they_leave() {
        let mut unlabeled = approval_flow();
        unlabeled.edges[1].branch = None;
        assert!(unlabeled.problems()[0].contains("approved or rejected"));

        let mut labeled = approval_flow();
        labeled.edges[0].branch = Some("true".into());
        assert!(labeled.problems()[0].contains("no branch"));
    }

    #[test]
    fn circles_need_somebody_who_can_end_them() {
        let mut asked = approval_flow();
        asked.edges.push(FlowEdge {
            from: "mark".into(),
            to: "ask".into(),
            branch: None,
        });
        assert_eq!(asked.problems(), [""; 0]);

        let mut endless = approval_flow();
        endless.edges.push(FlowEdge {
            from: "mark".into(),
            to: "mark".into(),
            branch: None,
        });
        assert!(endless.problems()[0].contains("circles at \"mark\""));
    }

    #[test]
    fn whoever_may_edit_may_also_run() {
        let access = FlowAccess {
            run: vec![Trustee::Group("sales".into())],
            edit: vec![Trustee::User("nora".into())],
        };
        let level = |user: &str, groups: &[&str]| {
            access.level(&Actor {
                user: user.into(),
                groups: groups.iter().map(|&group| group.into()).collect(),
                ..Actor::default()
            })
        };
        assert_eq!(level("nora", &["sales"]), Some(FlowLevel::Edit));
        assert_eq!(level("emil", &["sales"]), Some(FlowLevel::Run));
        assert_eq!(level("emil", &[]), None);
    }
}
