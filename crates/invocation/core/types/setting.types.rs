use std::collections::BTreeMap;
use std::fmt;

use crate::types::fault::Fault;

const HIDDEN: &str = "a hidden value";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setting {
    pub name: &'static str,
    pub required: bool,
    pub secret: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub(crate) fn of(text: String) -> Self {
        Self(text)
    }

    #[must_use]
    pub fn exposed(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, form: &mut fmt::Formatter<'_>) -> fmt::Result {
        form.write_str(HIDDEN)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    texts: BTreeMap<&'static str, String>,
    secrets: BTreeMap<&'static str, Secret>,
}

impl Settings {
    pub(crate) fn hold(&mut self, name: &'static str, text: String) {
        self.texts.insert(name, text);
    }

    pub(crate) fn hide(&mut self, name: &'static str, secret: Secret) {
        self.secrets.insert(name, secret);
    }

    pub fn text(&self, name: &str) -> Result<&str, Fault> {
        let held = self.texts.get(name).map(String::as_str);
        held.ok_or_else(|| Fault::Unset(name.to_string()))
    }

    pub fn secret(&self, name: &str) -> Result<&Secret, Fault> {
        let held = self.secrets.get(name);
        held.ok_or_else(|| Fault::Unset(name.to_string()))
    }
}
