use std::collections::BTreeSet;

use crate::types::argument::{Command, Flag, Group, Kind, Limit, Value, Values};
use crate::types::fault::Fault;

const MARK: &str = "--";
const SHORT: char = '-';
const JOINED: char = '=';
const ON: &str = "true";
const OFF: &str = "false";

fn admitted(kind: Kind) -> String {
    match kind {
        Kind::Switch => format!("no value, {ON} or {OFF}"),
        Kind::Text => "a text that is not empty".to_string(),
        Kind::Number { from, to } => format!("a whole number from {from} to {to}"),
        Kind::Choice(words) => format!("one of {}", words.join(", ")),
        Kind::Form { says, .. } => says.to_string(),
    }
}

fn valued(flag: &Flag, given: Option<&str>) -> Result<Value, Fault> {
    let Some(word) = given else {
        return match flag.kind {
            Kind::Switch => Ok(Value::Switch(true)),
            kind => Err(Fault::Valueless {
                flag: flag.name.to_string(),
                admits: admitted(kind),
            }),
        };
    };
    let text = |holds: bool| holds.then(|| Value::Text(word.to_string()));
    let value = match flag.kind {
        Kind::Switch => [(ON, true), (OFF, false)]
            .into_iter()
            .find_map(|(name, on)| (name == word).then_some(Value::Switch(on))),
        Kind::Text => text(!word.trim().is_empty()),
        Kind::Number { from, to } => word
            .parse::<i64>()
            .ok()
            .filter(|number| (from..=to).contains(number))
            .map(Value::Number),
        Kind::Choice(words) => text(words.contains(&word)),
        Kind::Form { admits, .. } => text(admits(word)),
    };
    value.ok_or_else(|| Fault::Refused {
        flag: flag.name.to_string(),
        found: word.to_string(),
        admits: admitted(flag.kind),
    })
}

fn follows(kind: Kind, next: &str) -> bool {
    match kind {
        Kind::Switch => [ON, OFF].contains(&next),
        Kind::Text | Kind::Number { .. } | Kind::Choice(_) | Kind::Form { .. } => {
            !next.starts_with(MARK)
        }
    }
}

fn judged(group: &Group, named: &BTreeSet<&str>) -> Option<Fault> {
    let count = group
        .flags
        .iter()
        .filter(|flag| named.contains(*flag))
        .count();
    let named = || group.flags.iter().map(ToString::to_string).collect();
    match group.limit {
        Limit::Least => (count == 0).then(|| Fault::NoneOf(named())),
        Limit::Most => (count > 1).then(|| Fault::Several(named())),
    }
}

pub fn read<'held>(
    command: &Command<'held>,
    words: &[String],
) -> Result<Values<'held>, Vec<Fault>> {
    let mut values = Values::default();
    let mut faults = Vec::new();
    let mut named = BTreeSet::new();
    let mut operands = command.operands.iter().copied();
    let mut words = words.iter().map(String::as_str).peekable();
    while let Some(word) = words.next() {
        if !word.starts_with(SHORT) || word.len() == 1 {
            match operands.next() {
                Some(name) => values.hold(name, Value::Text(word.to_string())),
                None => faults.push(Fault::Stray(word.to_string())),
            }
            continue;
        }
        let (name, joined) = word
            .split_once(JOINED)
            .map_or((word, None), |(name, value)| (name, Some(value)));
        let known = name.strip_prefix(MARK).and_then(|name| {
            let mut flags = command.flags.iter();
            flags.find(|flag| flag.name == name)
        });
        let Some(flag) = known else {
            faults.push(Fault::Unknown(name.to_string()));
            if joined.is_none() {
                words.next_if(|next| !next.starts_with(SHORT));
            }
            continue;
        };
        let given = joined.or_else(|| words.next_if(|next| follows(flag.kind, next)));
        if !named.insert(flag.name) {
            faults.push(Fault::Twice(flag.name.to_string()));
            continue;
        }
        match valued(flag, given) {
            Ok(value) => values.hold(flag.name, value),
            Err(fault) => faults.push(fault),
        }
    }
    faults.extend(operands.map(|name| Fault::Lacking(name.to_string())));
    let missing = command
        .flags
        .iter()
        .filter(|flag| flag.required && !named.contains(flag.name));
    faults.extend(missing.map(|flag| Fault::Missing(flag.name.to_string())));
    faults.extend(
        command
            .groups
            .iter()
            .filter_map(|group| judged(group, &named)),
    );
    if faults.is_empty() {
        Ok(values)
    } else {
        Err(faults)
    }
}
