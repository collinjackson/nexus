use serde_json::Value;

use super::{Asked, Driver};
use crate::driver::Out;
use crate::event::WbEvent;

#[derive(Clone, Copy)]
pub(super) enum LevelPick {
    Explicit(&'static str),
    Default,
    RestoreDefault,
}

const LEVEL_MODEL_REFUSED: &str = "The model change was refused, so the thinking level was not applied.";
const LEVEL_DEFAULT_UNKNOWN: &str = "The agent did not report this model's default thinking level.";

pub(super) enum LevelState {
    Unknown,
    AwaitingModel,
    Unavailable,
    Reported(LevelOptions),
}

impl LevelState {
    fn options(&self) -> Option<&LevelOptions> {
        match self {
            Self::Reported(options) => Some(options),
            Self::Unknown | Self::AwaitingModel | Self::Unavailable => None,
        }
    }
}

pub(super) struct LevelOptions {
    current: Option<String>,
    default: Option<String>,
    values: Option<Vec<String>>,
}

impl LevelOptions {
    fn read(config: &Value, previous_default: Option<&str>, use_current: bool) -> Self {
        let current = field(config, "currentValue").map(String::from);
        let values = config.get("options").and_then(Value::as_array).map(|options| {
            options
                .iter()
                .flat_map(|option| match option.get("options").and_then(Value::as_array) {
                    Some(group) => group.as_slice(),
                    None => std::slice::from_ref(option),
                })
                .filter_map(|option| field(option, "value").map(String::from))
                .collect::<Vec<_>>()
        });
        let mut levels = Self {
            current,
            default: None,
            values,
        };
        // A load can restore an override. Only a fresh session or a model change can supply a default as currentValue.
        levels.default = field(config, "defaultValue")
            .filter(|value| levels.accepts(value))
            .or_else(|| {
                levels
                    .values
                    .as_ref()?
                    .iter()
                    .find(|value| *value == "default")
                    .map(String::as_str)
            })
            .or_else(|| previous_default.filter(|value| levels.accepts(value)))
            .or_else(|| {
                levels
                    .current
                    .as_deref()
                    .filter(|value| use_current && levels.accepts(value))
            })
            .map(String::from);
        levels
    }

    fn accepts(&self, value: &str) -> bool {
        self.values
            .as_ref()
            .is_none_or(|values| values.iter().any(|listed| listed == value))
    }
}

pub(super) fn field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

pub(super) fn option<'a>(snapshot: &'a Value, id: &str) -> Option<&'a Value> {
    snapshot
        .get("configOptions")?
        .as_array()?
        .iter()
        .find(|option| field(option, "id") == Some(id))
}

impl Driver {
    pub(super) fn refresh_levels(&mut self, snapshot: &Value, use_current: bool) {
        let Some(profile) = &self.profile.levels else {
            return;
        };
        let Some(config) = option(snapshot, profile.option) else {
            return;
        };
        let previous_default = self.levels.options().and_then(|levels| levels.default.as_deref());
        self.levels = LevelState::Reported(LevelOptions::read(config, previous_default, use_current));
    }

    pub(super) fn config_updated(&mut self, update: &Value) {
        let Some(profile) = &self.profile.levels else {
            return;
        };
        let reported_model = option(update, "model").and_then(|model| field(model, "currentValue"));
        if reported_model.is_none() && option(update, profile.option).is_none() {
            return;
        }
        // A notification can precede the model reply. Use its levels only if that model request succeeds.
        let pending = self
            .asked
            .iter_mut()
            .filter_map(|(id, asked)| match asked {
                Asked::Model {
                    model, config_update, ..
                } if reported_model.is_none_or(|reported| reported == model) => Some((id, config_update)),
                _ => None,
            })
            .max_by_key(|(id, _)| *id);
        if let Some((_, config_update)) = pending {
            *config_update = Some(update.clone());
            return;
        }
        if self.loading || reported_model.is_none_or(|model| Some(model) == self.model.as_deref()) {
            self.refresh_levels(update, matches!(self.levels, LevelState::AwaitingModel));
            if matches!(self.levels, LevelState::AwaitingModel) && reported_model.is_some() {
                self.levels = LevelState::Unavailable;
            }
        }
    }

    /// Wait for the model reply before resolving Default or validating an explicit level.
    pub(super) fn set_level(&mut self, request: Option<String>, pick: LevelPick) -> Vec<Out> {
        let Some(profile) = &self.profile.levels else {
            return self.level_answered(request, None);
        };
        if self.changing_model() {
            self.held_levels.push((request, pick));
            return Vec::new();
        }
        if matches!(self.levels, LevelState::Unavailable) {
            let error = matches!(pick, LevelPick::Explicit(_)).then(|| self.unsupported_level().into());
            return self.level_answered(request, error);
        }
        let options = self.levels.options();
        let value = match pick {
            LevelPick::Explicit(value) if options.is_some_and(|levels| !levels.accepts(value)) => {
                return self.level_answered(request, Some(self.unsupported_level().into()));
            }
            LevelPick::Explicit(value) => value,
            LevelPick::Default | LevelPick::RestoreDefault => {
                let Some((levels, default)) = options.and_then(|levels| Some((levels, levels.default.as_ref()?)))
                else {
                    let error = matches!(pick, LevelPick::Default).then(|| LEVEL_DEFAULT_UNKNOWN.into());
                    return self.level_answered(request, error);
                };
                if matches!(pick, LevelPick::RestoreDefault) && levels.current.as_ref() == Some(default) {
                    return self.level_answered(request, None);
                }
                default
            }
        };
        let value = value.to_string();
        let option = profile.option;
        self.set_option(Asked::Level(request), option, &value)
            .into_iter()
            .collect()
    }

    fn changing_model(&self) -> bool {
        self.asked.values().any(|asked| matches!(asked, Asked::Model { .. }))
    }

    pub(super) fn release_levels(&mut self, model_refused: bool) -> Vec<Out> {
        if !model_refused && self.changing_model() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (request, pick) in std::mem::take(&mut self.held_levels) {
            out.extend(if model_refused {
                self.level_answered(request, Some(LEVEL_MODEL_REFUSED.into()))
            } else {
                self.set_level(request, pick)
            });
        }
        out
    }

    pub(super) fn level_answered(&mut self, request: Option<String>, error: Option<String>) -> Vec<Out> {
        if let Some(request_id) = request {
            return vec![Out::Ack { request_id, error }];
        }
        let mut out = Vec::new();
        if let Some(error) = error {
            out.push(Out::Event(WbEvent::Notice {
                text: format!(
                    "{} did not take this session's thinking level: {error}",
                    self.profile.name
                ),
            }));
        }
        out.extend(self.settled());
        out
    }
}
