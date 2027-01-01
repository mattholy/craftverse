use super::{RegistrationError, Registry, Source, StableId};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tag {
    id: StableId,
    members: Vec<String>,
}

#[derive(Debug, Default)]
pub struct ResolvedTags(BTreeMap<StableId, BTreeSet<StableId>>);

impl ResolvedTags {
    pub fn members(&self, tag: &str) -> Option<&BTreeSet<StableId>> {
        self.0.get(tag)
    }
}

struct Definition<'a> {
    path: &'a str,
    blocks: BTreeSet<StableId>,
    children: Vec<StableId>,
}

impl Registry {
    /// Collect all definitions first, then resolve without recursive calls.
    pub fn resolve_tags(&self, sources: &[Source<'_>]) -> Result<ResolvedTags, RegistrationError> {
        let mut definitions = BTreeMap::<StableId, Definition>::new();
        let mut referenced = BTreeSet::new();
        for source in sources {
            let tag: Tag = source.parse()?;
            let error = |reason: String| RegistrationError::new(source.path, reason);
            let namespace = tag.id.package();
            if tag.id.kind() != "tag" {
                return Err(error(format!("expected tag ID {}", tag.id.as_str())));
            }
            if self.manifest(namespace).is_none() {
                return Err(error(format!("unknown tag namespace {namespace}")));
            }
            if let Some(first) = definitions.get(&tag.id) {
                return Err(error(format!(
                    "duplicate tag #{} first declared at {}",
                    tag.id.as_str(),
                    first.path
                )));
            }
            let mut definition = Definition {
                path: source.path,
                blocks: BTreeSet::new(),
                children: Vec::new(),
            };
            for member in tag.members {
                if let Some(name) = member.strip_prefix('#') {
                    let id = StableId::try_from(name.to_owned())
                        .and_then(|id| id.require("tag"))
                        .map_err(error)?;
                    referenced.insert(id.clone());
                    definition.children.push(id);
                } else {
                    definition.blocks.insert(
                        StableId::try_from(member)
                            .and_then(|id| id.require("block"))
                            .map_err(error)?,
                    );
                }
            }
            definitions.insert(tag.id, definition);
        }
        let mut result = ResolvedTags::default();
        // Start at roots to retain the outermost dependency in diagnostics.
        // The second pass also visits components consisting entirely of cycles.
        let roots = definitions.keys().filter(|id| !referenced.contains(*id));
        for root in roots.chain(definitions.keys()) {
            if result.0.contains_key(root) {
                continue;
            }
            let mut active = BTreeSet::from([root]);
            let mut stack = vec![(root, definitions[root].children.iter())];
            while let Some((id, children)) = stack.last_mut() {
                let id = *id;
                let definition = &definitions[id];
                if let Some(child) = children.next() {
                    if result.0.contains_key(child) {
                        continue;
                    }
                    let Some(next) = definitions.get(child) else {
                        return Err(chain_error(
                            &stack,
                            definition.path,
                            "missing tag",
                            &format!("#{}", child.as_str()),
                        ));
                    };
                    if !active.insert(child) {
                        return Err(chain_error(
                            &stack,
                            definition.path,
                            "cycle",
                            &format!("#{}", child.as_str()),
                        ));
                    }
                    stack.push((child, next.children.iter()));
                    continue;
                }
                for block in &definition.blocks {
                    if self.block(block.as_str()).is_none() {
                        return Err(chain_error(
                            &stack,
                            definition.path,
                            "missing block",
                            block.as_str(),
                        ));
                    }
                }
                let mut blocks = definition.blocks.clone();
                for child in &definition.children {
                    blocks.extend(result.0[child].iter().cloned());
                }
                result.0.insert(id.clone(), blocks);
                active.remove(id);
                stack.pop();
            }
        }
        Ok(result)
    }
}

fn chain_error(
    stack: &[(&StableId, std::slice::Iter<'_, StableId>)],
    path: &str,
    reason: &str,
    target: &str,
) -> RegistrationError {
    let chain = stack
        .iter()
        .map(|(id, _)| format!("#{}", id.as_str()))
        .collect::<Vec<_>>()
        .join(" -> ");
    RegistrationError::new(path, format!("{reason}: {chain} -> {target}"))
}
