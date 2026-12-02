use std::collections::BTreeSet;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Level {
    Observe,
    Execute,
    Manage,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Operation {
    View,
    Invoke,
    Dispatch,
    SetRoutes,
    Delegate,
}

impl Operation {
    fn minimum(self) -> Level {
        match self {
            Self::View => Level::Observe,
            Self::Invoke | Self::Dispatch => Level::Execute,
            Self::SetRoutes | Self::Delegate => Level::Manage,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Grant {
    level: Level,
    operations: BTreeSet<Operation>,
    resources: BTreeSet<(String, String)>,
    branch: Vec<String>,
    expires: Option<Instant>,
}

impl Grant {
    pub fn channel(node: String, channel: String) -> Self {
        Self { level: Level::Execute, operations: BTreeSet::from([Operation::Invoke]), resources: BTreeSet::from([(node, channel)]), branch: Vec::new(), expires: None }
    }

    pub fn allows(&self, operation: Operation, node: &str, channel: &str, branch: &[String], now: Instant) -> bool {
        self.level >= operation.minimum()
            && self.operations.contains(&operation)
            && self.resources.iter().any(|(bound_node, bound_channel)| bound_node == node && bound_channel == channel)
            && branch.starts_with(&self.branch)
            && self.expires.is_none_or(|expires| now < expires)
    }

    pub fn allows_child(&self, child: &Self, now: Instant) -> bool {
        self.level == Level::Manage && self.operations.contains(&Operation::Delegate)
            && self.expires.is_none_or(|expires| now < expires)
            && child.level <= self.level && child.operations.is_subset(&self.operations)
            && child.operations.iter().all(|operation| child.level >= operation.minimum())
            && child.resources.is_subset(&self.resources)
            && child.branch.len() > self.branch.len() && child.branch.starts_with(&self.branch)
            && self.expires.is_none_or(|expires| child.expires.is_some_and(|child_expiry| child_expiry <= expires))
            && child.expires.is_none_or(|expires| now < expires)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_is_not_permission_and_children_cannot_expand_scope() {
        let now = Instant::now();
        let mut parent = Grant::channel("node".into(), "agent".into());
        assert!(parent.allows(Operation::Invoke, "node", "agent", &[], now));
        assert!(!parent.allows(Operation::Dispatch, "node", "agent", &[], now));
        let mut child = parent.clone();
        child.branch.push("review".into());
        assert!(!parent.allows_child(&child, now));
        parent.level = Level::Manage;
        parent.operations.insert(Operation::Delegate);
        assert!(parent.allows_child(&child, now));
        assert!(!child.allows(Operation::Invoke, "node", "agent", &["other".into()], now));
        child.resources.insert(("foreign".into(), "agent".into()));
        assert!(!parent.allows_child(&child, now));
    }
}