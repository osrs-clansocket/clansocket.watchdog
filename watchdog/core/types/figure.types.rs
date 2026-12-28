use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub type Named = BTreeMap<String, u64>;
pub type Section = BTreeMap<String, Count>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Count {
    One(u64),
    Named(Named),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub totals: Section,
    pub health: Section,
    pub mix: Named,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tally {
    pub since_ms: i64,
    pub started_at_ms: i64,
    pub earlier: Counts,
    pub current: Counts,
}
