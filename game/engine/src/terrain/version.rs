use super::{Generator, OreBand, Scales, VERSION, Wind};
use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Eq)]
pub enum RestoreError {
    MigrationRequired { saved: u32, current: u32 },
    InvalidSettings,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest<T> {
    version: u32,
    settings: T,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    seed: u64,
    sea_level: i64,
    ore: OreBand,
    wind: Wind,
    scales: Scales,
    #[serde(default, skip_serializing_if = "is_zero")]
    foothills: u8,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    wild: bool,
    #[serde(default, skip_serializing_if = "is_zero")]
    circulation: u8,
    #[serde(default, skip_serializing_if = "is_zero")]
    valleys: u8,
    #[serde(default, skip_serializing_if = "is_zero")]
    regions: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    highlands: Option<super::Highlands>,
}

pub(super) fn is_zero(v: &u8) -> bool {
    *v == 0
}

impl Generator {
    pub fn manifest(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(&Manifest {
            version: VERSION,
            settings: Settings {
                seed: self.seed,
                sea_level: super::SEA_LEVEL,
                ore: self.ore,
                wind: self.wind,
                scales: self.scales,
                foothills: self.foothills,
                wild: self.wild,
                circulation: u8::from(self.wild),
                valleys: u8::from(self.wild),
                regions: 2 * u8::from(self.wild),
                highlands: self.highlands,
            },
        })
    }

    pub fn restore(json: &str) -> Result<Self, RestoreError> {
        let saved: Manifest<serde_json::Value> =
            serde_json::from_str(json).map_err(|_| RestoreError::InvalidSettings)?;
        if saved.version != VERSION {
            return Err(RestoreError::MigrationRequired {
                saved: saved.version,
                current: VERSION,
            });
        }
        let settings: Settings =
            serde_json::from_value(saved.settings).map_err(|_| RestoreError::InvalidSettings)?;
        if settings.sea_level != super::SEA_LEVEL
            || settings.regions != 2 * u8::from(settings.wild)
            || settings.valleys != u8::from(settings.wild)
            || settings.circulation != u8::from(settings.wild)
        {
            return Err(RestoreError::InvalidSettings);
        }
        Self::new(settings.seed)
            .with_wild(settings.wild)
            .with_wind(settings.wind)
            .with_ore(settings.ore)
            .and_then(|g| g.with_highlands(settings.highlands))
            .and_then(|g| g.with_scales(settings.scales))
            .and_then(|g| g.with_foothills(settings.foothills))
            .ok_or(RestoreError::InvalidSettings)
    }
}
