use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy)]
pub enum Kind<'held> {
    Switch,
    Text,
    Number {
        from: i64,
        to: i64,
    },
    Choice(&'held [&'held str]),
    Form {
        admits: fn(&str) -> bool,
        says: &'held str,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct Flag<'held> {
    pub name: &'held str,
    pub kind: Kind<'held>,
    pub required: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    Least,
    Most,
}

#[derive(Debug, Clone, Copy)]
pub struct Group<'held> {
    pub flags: &'held [&'held str],
    pub limit: Limit,
}

#[derive(Debug, Clone, Copy)]
pub struct Command<'held> {
    pub operands: &'held [&'held str],
    pub flags: &'held [Flag<'held>],
    pub groups: &'held [Group<'held>],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Switch(bool),
    Text(String),
    Number(i64),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Values<'held> {
    held: BTreeMap<&'held str, Value>,
}

impl<'held> Values<'held> {
    pub(crate) fn hold(&mut self, name: &'held str, value: Value) {
        self.held.insert(name, value);
    }

    #[must_use]
    pub fn is_on(&self, name: &str) -> bool {
        self.switch(name) == Some(true)
    }

    #[must_use]
    pub fn switch(&self, name: &str) -> Option<bool> {
        match self.held.get(name)? {
            Value::Switch(is_on) => Some(*is_on),
            Value::Text(_) | Value::Number(_) => None,
        }
    }

    #[must_use]
    pub fn text(&self, name: &str) -> Option<&str> {
        match self.held.get(name)? {
            Value::Text(text) => Some(text),
            Value::Switch(_) | Value::Number(_) => None,
        }
    }

    #[must_use]
    pub fn number(&self, name: &str) -> Option<i64> {
        match self.held.get(name)? {
            Value::Number(number) => Some(*number),
            Value::Switch(_) | Value::Text(_) => None,
        }
    }
}
