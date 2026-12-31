use serde::{Deserialize, Serialize};

use crate::figure_types::Tally;
use crate::incident_types::Incident;
use crate::sample_types::Sample;

pub const SCHEMA: u32 = 1;

pub const SECOND_MS: i64 = 1_000;
pub const MINUTE_MS: i64 = 60 * SECOND_MS;
pub const HOUR_MS: i64 = 60 * MINUTE_MS;
pub const DAY_MS: i64 = 24 * HOUR_MS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Range {
    #[serde(rename = "24h")]
    Day,
    #[serde(rename = "7d")]
    Week,
    #[serde(rename = "30d")]
    Month,
    #[serde(rename = "90d")]
    Quarter,
}

impl Range {
    pub const ALL: [Self; 4] = [Self::Day, Self::Week, Self::Month, Self::Quarter];

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "24h" => Some(Self::Day),
            "7d" => Some(Self::Week),
            "30d" => Some(Self::Month),
            "90d" => Some(Self::Quarter),
            _ => None,
        }
    }

    pub fn span_ms(self) -> i64 {
        match self {
            Self::Day => DAY_MS,
            Self::Week => 7 * DAY_MS,
            Self::Month => 30 * DAY_MS,
            Self::Quarter => 90 * DAY_MS,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Peaks {
    pub plugins: f64,
    pub streams: f64,
    pub consumers: f64,
    pub events_in: f64,
    pub events_out: f64,
    pub latency_ms: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    pub start_ms: i64,
    pub uptime: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    pub range: Range,
    pub uptime: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchdogFacts {
    pub version: &'static str,
    pub started_at_ms: i64,
    pub last_probe_ms: Option<i64>,
    pub last_probe_ok: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
    pub schema: u32,
    pub range: Range,
    pub from_ms: i64,
    pub to_ms: i64,
    pub uptime: Option<f64>,
    pub peaks: Peaks,
    pub samples: Vec<Sample>,
    pub days: Vec<Day>,
    pub watchdog: WatchdogFacts,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TotalReport {
    pub schema: u32,
    #[serde(flatten)]
    pub tally: Tally,
    pub watchdog: WatchdogFacts,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IncidentReport {
    pub schema: u32,
    pub incidents: Vec<Incident>,
    pub ranges: Vec<Span>,
    pub days: Vec<Day>,
    pub watchdog: WatchdogFacts,
}
