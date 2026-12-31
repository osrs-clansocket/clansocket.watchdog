use std::mem::replace;

use serde_json::Value;

use crate::figure_types::{Count, Counts, Named, Section, Tally};

const RATIO: &str = "Ratio";
const NAME_LENGTH: usize = 48;
const NAMES: usize = 128;

fn is_word(name: &str) -> bool {
    let is_plain = |letter: char| {
        letter.is_ascii_lowercase() || letter.is_ascii_digit() || " _-".contains(letter)
    };
    name.len() <= NAME_LENGTH && name.chars().all(is_plain)
}

fn is_field(name: &str) -> bool {
    name.len() <= NAME_LENGTH
        && name.chars().all(|letter| letter.is_ascii_alphanumeric())
        && !name.ends_with(RATIO)
}

fn named(map: &Value) -> Named {
    let held = map.as_object().into_iter().flatten();
    held.filter(|(name, _)| is_word(name))
        .filter_map(|(name, count)| Some((name.clone(), count.as_u64()?)))
        .take(NAMES)
        .collect()
}

fn section(fields: &Value) -> Section {
    let count = |value: &Value| {
        let one = value.as_u64().map(Count::One);
        one.or_else(|| value.is_object().then(|| Count::Named(named(value))))
    };
    let held = fields.as_object().into_iter().flatten();
    held.filter(|(name, _)| is_field(name))
        .filter_map(|(name, value)| Some((name.clone(), count(value)?)))
        .take(NAMES)
        .collect()
}

fn add_named(held: &mut Named, more: Named) {
    for (name, count) in more {
        let sum = held.entry(name).or_default();
        *sum = sum.saturating_add(count);
    }
}

fn add_section(held: &mut Section, more: Section) {
    for (name, count) in more {
        match (held.get_mut(&name), count) {
            (Some(Count::One(sum)), Count::One(count)) => *sum = sum.saturating_add(count),
            (Some(Count::Named(sums)), Count::Named(counts)) => add_named(sums, counts),
            (_, count) => {
                held.insert(name, count);
            }
        }
    }
}

impl Counts {
    pub fn read(totals: &Value, health: &Value, mix: &Value) -> Self {
        Self {
            totals: section(totals),
            health: section(health),
            mix: named(mix),
        }
    }

    fn add(&mut self, more: Self) {
        add_section(&mut self.totals, more.totals);
        add_section(&mut self.health, more.health);
        add_named(&mut self.mix, more.mix);
    }
}

impl Tally {
    pub fn begun(started_at_ms: i64, current: Counts) -> Self {
        Self {
            since_ms: started_at_ms,
            started_at_ms,
            earlier: Counts::default(),
            current,
        }
    }

    pub fn take(&mut self, started_at_ms: i64, current: Counts) {
        let before = replace(&mut self.current, current);
        if self.started_at_ms != started_at_ms {
            self.earlier.add(before);
            self.started_at_ms = started_at_ms;
        }
    }
}

#[cfg(test)]
#[path = "../tests/figure.test.rs"]
mod tests;
