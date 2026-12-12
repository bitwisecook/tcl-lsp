// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

use serde_json::{Value, json};
use tcl_bigip::value::{MonitorExpression, MonitorMode, ObjectPath};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MonitorPolicy {
    Inherit,
    Disabled,
    AllOf(Vec<ObjectPath>),
    AtLeast {
        minimum: usize,
        monitors: Vec<ObjectPath>,
    },
}

impl MonitorPolicy {
    /// Parse the qualified monitor expression used by tmsh configuration.
    ///
    /// # Errors
    /// Rejects unrecognised expressions, unqualified names and invalid thresholds.
    pub fn parse(expression: &str) -> Result<Self, MonitorPolicyError> {
        let parsed = MonitorExpression::try_parse(expression).ok_or(MonitorPolicyError)?;
        let monitors = parsed
            .monitors
            .iter()
            .map(|path| ObjectPath::parse_qualified(path).map_err(|_| MonitorPolicyError))
            .collect::<Result<Vec<_>, _>>()?;
        match parsed.mode {
            MonitorMode::Default => Ok(Self::Inherit),
            MonitorMode::None => Ok(Self::Disabled),
            MonitorMode::Single | MonitorMode::All => Ok(Self::AllOf(monitors)),
            MonitorMode::MinOf => {
                let minimum = parsed
                    .minimum
                    .and_then(|value| usize::try_from(value).ok())
                    .filter(|minimum| (1..=monitors.len()).contains(minimum))
                    .ok_or(MonitorPolicyError)?;
                Ok(Self::AtLeast { minimum, monitors })
            }
        }
    }

    /// Render a validated policy as a canonical tmsh expression.
    ///
    /// # Errors
    /// Returns an error for an empty explicit policy or invalid threshold.
    pub fn tmsh_expression(&self) -> Result<String, MonitorPolicyError> {
        let (mode, minimum, paths) = match self {
            Self::Inherit => return Ok(MonitorMode::Default.as_str().into()),
            Self::Disabled => return Ok(MonitorMode::None.as_str().into()),
            Self::AllOf(paths) if !paths.is_empty() => (MonitorMode::All, None, paths),
            Self::AtLeast { minimum, monitors } if (1..=monitors.len()).contains(minimum) => (
                MonitorMode::MinOf,
                Some(i64::try_from(*minimum).map_err(|_| MonitorPolicyError)?),
                monitors,
            ),
            _ => return Err(MonitorPolicyError),
        };
        let expression = MonitorExpression {
            mode,
            minimum,
            monitors: paths.iter().map(ToString::to_string).collect(),
            ..MonitorExpression::default()
        };
        Ok(expression.to_string())
    }

    /// Portable object projection shared by read drivers.
    #[must_use]
    pub fn projection(&self) -> Value {
        let paths =
            |monitors: &[ObjectPath]| monitors.iter().map(ToString::to_string).collect::<Vec<_>>();
        match self {
            Self::Inherit => json!({"mode":"inherit"}),
            Self::Disabled => json!({"mode":"disabled"}),
            Self::AllOf(monitors) => json!({"mode":"all_of", "monitors":paths(monitors)}),
            Self::AtLeast { minimum, monitors } => {
                json!({"mode":"at_least", "minimum":minimum, "monitors":paths(monitors)})
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("unrecognised monitor expression or invalid monitor policy")]
pub struct MonitorPolicyError;
