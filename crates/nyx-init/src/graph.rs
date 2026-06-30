//! Dependency-graph resolution: a deterministic topological start order, with
//! missing-dependency and cycle detection.

use std::collections::BTreeMap;

use crate::service::ServiceSpec;

/// Why the service graph could not be resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InitError {
    /// A service depends on something that was never declared.
    UnknownDependency { service: String, dep: String },
    /// A dependency cycle, given as the path of service ids that closes it.
    Cycle(Vec<String>),
}

impl std::fmt::Display for InitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InitError::UnknownDependency { service, dep } => {
                write!(f, "service '{service}' depends on unknown service '{dep}'")
            }
            InitError::Cycle(path) => write!(f, "dependency cycle: {}", path.join(" -> ")),
        }
    }
}

impl std::error::Error for InitError {}

/// Produce a start order in which every service appears after all of its
/// dependencies. Deterministic (services are visited in id order).
pub fn topo_order(specs: &BTreeMap<String, ServiceSpec>) -> Result<Vec<String>, InitError> {
    // Validate dependencies first for clear errors.
    for spec in specs.values() {
        for dep in &spec.deps {
            if !specs.contains_key(dep) {
                return Err(InitError::UnknownDependency {
                    service: spec.id.clone(),
                    dep: dep.clone(),
                });
            }
        }
    }

    // 0 = unvisited, 1 = on the current path (gray), 2 = done (black).
    let mut color: BTreeMap<String, u8> = BTreeMap::new();
    let mut order = Vec::with_capacity(specs.len());
    let mut path = Vec::new();

    for id in specs.keys() {
        if color.get(id).copied().unwrap_or(0) == 0 {
            dfs(id, specs, &mut color, &mut order, &mut path)?;
        }
    }
    Ok(order)
}

fn dfs(
    node: &str,
    specs: &BTreeMap<String, ServiceSpec>,
    color: &mut BTreeMap<String, u8>,
    order: &mut Vec<String>,
    path: &mut Vec<String>,
) -> Result<(), InitError> {
    color.insert(node.to_string(), 1);
    path.push(node.to_string());

    let mut deps = specs[node].deps.clone();
    deps.sort();
    for dep in deps {
        match color.get(&dep).copied().unwrap_or(0) {
            0 => dfs(&dep, specs, color, order, path)?,
            1 => {
                // `dep` is on the current path — reconstruct the cycle.
                let start = path.iter().position(|n| n == &dep).unwrap_or(0);
                let mut cycle = path[start..].to_vec();
                cycle.push(dep.clone());
                return Err(InitError::Cycle(cycle));
            }
            _ => {}
        }
    }

    color.insert(node.to_string(), 2);
    path.pop();
    order.push(node.to_string()); // post-order: deps land before dependents
    Ok(())
}
