//! The environment variables that the configuration reads. Each crate reads its
//! own variables from an `Env`, so a test hands in a map instead of changing
//! the environment of the process.

use std::collections::HashMap;

use anyhow::{Result, bail};

#[derive(Debug, Default)]
pub struct Env(HashMap<String, String>);

impl Env {
    /// The variables of this process. A name or a value that is not UTF-8 counts as unset.
    pub fn process() -> Self {
        Self(std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).collect())
    }

    /// Exactly these variables, for tests.
    pub fn of(vars: &[(&str, &str)]) -> Self {
        Self(vars.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect())
    }

    /// The value as it is, also when it is empty.
    pub fn raw(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    /// The trimmed value. An empty value counts as unset.
    pub fn var(&self, name: &str) -> Option<String> {
        self.raw(name).map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned)
    }

    pub fn var_or(&self, name: &str, default: &str) -> String {
        self.var(name).unwrap_or_else(|| default.to_owned())
    }

    pub fn on_off(&self, name: &str, default: bool) -> Result<bool> {
        match self.var(name).as_deref() {
            None => Ok(default),
            Some("on") => Ok(true),
            Some("off") => Ok(false),
            Some(other) => bail!("unknown {name}={other} (expected on or off)"),
        }
    }

    pub fn parse_num<T: std::str::FromStr>(&self, name: &str, default: T) -> Result<T>
    where
        T::Err: std::fmt::Display,
    {
        match self.var(name) {
            None => Ok(default),
            Some(v) => v.parse().map_err(|e| anyhow::anyhow!("invalid {name}={v}: {e}")),
        }
    }
}
