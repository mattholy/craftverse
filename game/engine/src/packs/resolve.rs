use super::{Kind, Manifest, manifest::requirement};
use crate::{
    VERSION,
    registry::{Source, valid_package_id},
    save::Extension,
};
use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Immutable host library record. Source and verified content digest are host metadata.
#[derive(Clone, Copy)]
pub struct Package<'a> {
    pub source: &'a str,
    pub digest: &'a str,
    pub manifest: &'a str,
    pub files: &'a [Source<'a>],
}

#[derive(Debug, PartialEq, Eq)]
pub enum ResolveError {
    Manifest(String),
    InvalidRoot(String),
    Duplicate(String),
    Missing(String),
    Version(String),
    Conflict(String, String),
    Cycle(String),
    Limit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Locked {
    pub id: String,
    pub version: String,
    pub source: String,
    pub digest: String,
    pub gameplay: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lock {
    pub format: u32,
    pub engine: String,
    /// Dependencies precede dependents, with stable ID as tie breaker.
    pub packages: Vec<Locked>,
}

impl Lock {
    pub fn extensions(&self) -> Vec<Extension> {
        self.packages
            .iter()
            .filter(|p| p.gameplay)
            .map(|p| Extension {
                namespace: p.id.clone(),
                version: p.version.clone(),
                digest: p.digest.clone(),
            })
            .collect()
    }
}

#[derive(Clone)]
pub(super) struct Candidate<'a> {
    pub record: Package<'a>,
    pub manifest: Manifest,
    version: Version,
}

type Library<'a> = BTreeMap<String, Vec<Candidate<'a>>>;
type Selected<'a, 'data> = BTreeMap<&'a str, &'a Candidate<'data>>;

fn matches(req: &str, version: &Version) -> bool {
    if req.starts_with(|c: char| c.is_ascii_digit()) {
        Version::parse(req).is_ok_and(|v| v == *version)
    } else {
        VersionReq::parse(req).is_ok_and(|r| r.matches(version))
    }
}

fn order<'a, 'data>(
    mut chosen: Selected<'a, 'data>,
) -> Result<Vec<&'a Candidate<'data>>, ResolveError> {
    let mut result = Vec::new();
    while let Some((&first, _)) = chosen.first_key_value() {
        let (&id, _) = chosen
            .iter()
            .find(|(_, item)| {
                item.manifest
                    .dependencies
                    .keys()
                    .all(|key| !chosen.contains_key(key.as_str()))
            })
            .ok_or_else(|| ResolveError::Cycle(first.into()))?;
        result.push(chosen.remove(id).unwrap());
    }
    Ok(result)
}

// Re-evaluate earlier decisions when another edge constrains a shared dependency.
// Bound both search breadth and call depth on untrusted graphs.
fn search<'a, 'data>(
    library: &'a Library<'data>,
    roots: &'a BTreeMap<String, String>,
    chosen: Selected<'a, 'data>,
    engine: &Version,
    budget: &mut usize,
) -> Result<Vec<&'a Candidate<'data>>, ResolveError> {
    let mut pending = BTreeSet::new();
    for (id, req) in roots
        .iter()
        .chain(chosen.values().flat_map(|p| &p.manifest.dependencies))
    {
        match chosen.get(id.as_str()) {
            None => {
                pending.insert(id.as_str());
            }
            Some(item) if !matches(req, &item.version) => {
                return Err(ResolveError::Version(id.clone()));
            }
            _ => {}
        }
    }
    for (id, p) in &chosen {
        for (other, req) in &p.manifest.conflicts {
            if chosen
                .get(other.as_str())
                .is_some_and(|item| matches(req, &item.version))
            {
                return Err(ResolveError::Conflict((*id).into(), other.clone()));
            }
        }
    }
    let Some(id) = pending.pop_first() else {
        return order(chosen);
    };
    if chosen.len() >= 128 {
        return Err(ResolveError::Limit);
    }
    let options = library
        .get(id)
        .ok_or_else(|| ResolveError::Missing(id.into()))?;
    let mut failure = None;
    for item in options {
        *budget = budget.checked_sub(1).ok_or(ResolveError::Limit)?;
        if !matches(&item.manifest.engine, engine) {
            continue;
        }
        let mut next = chosen.clone();
        next.insert(id, item);
        match search(library, roots, next, engine, budget) {
            Ok(result) => return Ok(result),
            Err(ResolveError::Limit) => return Err(ResolveError::Limit),
            Err(error) => {
                failure.get_or_insert(error);
            }
        }
    }
    Err(failure.unwrap_or_else(|| ResolveError::Version(id.into())))
}

pub fn resolve(
    packages: &[Package<'_>],
    roots: &BTreeMap<String, String>,
) -> Result<Lock, ResolveError> {
    select(packages, roots).map(|(lock, _)| lock)
}

pub(super) fn select<'a>(
    packages: &[Package<'a>],
    roots: &BTreeMap<String, String>,
) -> Result<(Lock, Vec<Candidate<'a>>), ResolveError> {
    for (id, req) in roots {
        if !valid_package_id(id) || !requirement(req) {
            return Err(ResolveError::InvalidRoot(id.clone()));
        }
    }
    let mut library = Library::new();
    for &record in packages {
        let invalid = || ResolveError::Manifest(record.source.into());
        if record.source.trim().is_empty() || record.digest.trim().is_empty() {
            return Err(invalid());
        }
        let manifest = Manifest::parse(Source {
            path: record.source,
            json: record.manifest,
        })
        .map_err(|_| invalid())?;
        let version = Version::parse(&manifest.version).map_err(|_| invalid())?;
        library
            .entry(manifest.id.clone())
            .or_default()
            .push(Candidate {
                record,
                manifest,
                version,
            });
    }
    for (id, options) in &mut library {
        options.sort_by(|a, b| b.version.cmp(&a.version));
        if options
            .windows(2)
            .any(|pair| pair[0].version == pair[1].version)
        {
            return Err(ResolveError::Duplicate(id.clone()));
        }
    }
    let engine = Version::parse(VERSION).expect("workspace version");
    let selected = search(&library, roots, Selected::new(), &engine, &mut 16384)?;
    let packages = selected
        .iter()
        .map(|c| Locked {
            id: c.manifest.id.clone(),
            version: c.manifest.version.clone(),
            source: c.record.source.into(),
            digest: c.record.digest.into(),
            gameplay: matches!(c.manifest.kind, Kind::Mod { .. }),
        })
        .collect();
    Ok((
        Lock {
            format: 1,
            engine: VERSION.into(),
            packages,
        },
        selected.into_iter().cloned().collect(),
    ))
}
