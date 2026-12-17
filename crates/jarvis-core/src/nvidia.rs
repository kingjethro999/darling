//! NVIDIA's hosted models (build.nvidia.com, one `NVIDIA_API_KEY`): which model is good at
//! what, and how each one is asked to think or not. Chosen from a live test in December
//! 2026: Lightning, Bolt, Super VL, Laguna and Omni answered a tool call in about 1.2 s;
//! Kimi K3.1 Pro took 16 s and Step 5 39 s (strong, so they lead only the slow roles);
//! GLM 5.3 Flash and MiniMax M3.1 Flash timed out, so they are last-resort fallbacks.

use serde_json::{Value, json};

/// OpenAI-compatible chat endpoint for every NVIDIA chat model.
pub const CHAT_BASE: &str = "https://integrate.api.nvidia.com/v1";
/// Specialist endpoints (image generation, table predictions).
pub const AI_BASE: &str = "https://ai.api.nvidia.com/v1";

/// What a model takes in besides text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Media {
    Image,
    Video,
    Audio,
}

/// How a model's reasoning is switched on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Think {
    /// `chat_template_kwargs.enable_thinking`.
    Template,
    /// `reasoning_effort` with these levels, lowest first.
    Effort(&'static [&'static str]),
    /// Always reasons; nothing to set.
    Always,
    /// Not a reasoning model.
    No,
}

#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub id: &'static str,
    /// Context window in tokens.
    pub context: usize,
    pub media: &'static [Media],
    pub tools: bool,
    pub think: Think,
}

pub const LIGHTNING: &str = "nvidia/nemotron-3.5-lightning-30b-a3b";
pub const BOLT: &str = "nvidia/nemotron-3.5-bolt-e4b";
pub const SUPER_VL: &str = "nvidia/nemotron-3.5-super-vl-120b-a12b";
pub const OMNI: &str = "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning";
pub const KIMI: &str = "moonshotai/kimi-k3.1-pro";
pub const LAGUNA: &str = "poolside/laguna-xs-2.1";
pub const MINIMAX: &str = "minimaxai/minimax-m3.1-flash";
pub const STEP: &str = "stepfun-ai/step-5-preview";
pub const GLM: &str = "z-ai/glm-5.3-flash";
/// Reads quantum-computing calibration plots; no tools.
pub const ISING: &str = "nvidia/ising-calibration-1.5-31b";
pub const TRANSLATE: &str = "nvidia/riva-translate-4b-instruct-v2";
pub const DECIDE: &str = "nvidia/nemotron-3.5-decision-8b";

pub const MODELS: &[Model] = &[
    Model {
        id: LIGHTNING,
        context: 1_000_000,
        media: &[],
        tools: true,
        think: Think::Template,
    },
    Model {
        id: BOLT,
        context: 66_000,
        media: &[],
        tools: true,
        think: Think::Template,
    },
    Model {
        id: SUPER_VL,
        context: 262_000,
        media: &[Media::Image, Media::Video],
        tools: true,
        think: Think::Effort(&["none", "low", "high"]),
    },
    Model {
        id: OMNI,
        context: 262_000,
        media: &[Media::Image, Media::Video, Media::Audio],
        tools: true,
        think: Think::Template,
    },
    Model {
        id: KIMI,
        context: 1_000_000,
        media: &[Media::Image],
        tools: true,
        think: Think::Effort(&["low", "high", "max"]),
    },
    Model {
        id: LAGUNA,
        context: 262_000,
        media: &[],
        tools: true,
        think: Think::Always,
    },
    Model {
        id: MINIMAX,
        context: 262_000,
        media: &[Media::Image, Media::Video],
        tools: true,
        think: Think::Always,
    },
    Model {
        id: STEP,
        context: 1_000_000,
        media: &[Media::Image],
        tools: true,
        think: Think::Always,
    },
    Model {
        id: GLM,
        context: 1_000_000,
        media: &[Media::Image],
        tools: true,
        think: Think::Always,
    },
    Model {
        id: ISING,
        context: 262_000,
        media: &[Media::Image],
        tools: false,
        think: Think::No,
    },
];

pub fn model(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

/// Request fields that switch a model's reasoning off (`deep: false`, for quick replies)
/// or to its lowest useful level (`deep: true`, for planning and code), merged into the
/// request body. `None` when the model needs nothing.
pub fn tune(model_id: &str, deep: bool) -> Option<Value> {
    match model(model_id)?.think {
        Think::Template => Some(json!({ "chat_template_kwargs": { "enable_thinking": deep } })),
        Think::Effort(levels) => {
            // Off when the model allows it; otherwise its lowest level. Deep work asks for
            // the next level up where there is one.
            let level = if deep {
                levels.get(1).or(levels.first())
            } else {
                levels.first()
            };
            level.map(|l| json!({ "reasoning_effort": l }))
        }
        Think::Always | Think::No => None,
    }
}

/// Merges `extra`'s top-level fields into `body` (an object).
pub fn merge(body: &mut Value, extra: &Value) {
    if let (Some(b), Some(e)) = (body.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            b.insert(k.clone(), v.clone());
        }
    }
}

/// The team's NVIDIA models per role, best first: (model, think deeply).
pub fn team(role: crate::config::Role) -> &'static [(&'static str, bool)] {
    use crate::config::Role;
    match role {
        // Planning is one slow call: worth Kimi's 1M context and reasoning.
        Role::Planner => &[(KIMI, true), (SUPER_VL, true), (LIGHTNING, true)],
        // Workers make many quick tool calls.
        Role::Worker => &[(LIGHTNING, true), (SUPER_VL, false), (MINIMAX, false)],
        Role::Coder => &[(LAGUNA, true), (KIMI, true), (MINIMAX, false)],
        Role::Quick => &[(LIGHTNING, false), (BOLT, false)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasoning_is_switched_per_model() {
        assert_eq!(
            tune(LIGHTNING, false),
            Some(json!({"chat_template_kwargs": {"enable_thinking": false}}))
        );
        assert_eq!(
            tune(SUPER_VL, false),
            Some(json!({"reasoning_effort": "none"}))
        );
        assert_eq!(
            tune(SUPER_VL, true),
            Some(json!({"reasoning_effort": "low"}))
        );
        assert_eq!(tune(KIMI, false), Some(json!({"reasoning_effort": "low"})));
        assert_eq!(tune(KIMI, true), Some(json!({"reasoning_effort": "high"})));
        assert_eq!(tune(LAGUNA, true), None);
        assert_eq!(tune("someone/else", true), None);
    }

    #[test]
    fn merge_adds_and_overrides_fields() {
        let mut body = json!({"model": "m", "temperature": 0.3});
        merge(&mut body, &json!({"temperature": 1.0, "seed": 1}));
        assert_eq!(body, json!({"model": "m", "temperature": 1.0, "seed": 1}));
        merge(&mut body, &Value::Null);
        assert_eq!(body["seed"], 1);
    }

    #[test]
    fn every_team_model_is_catalogued_with_tools() {
        use crate::config::Role;
        for role in [Role::Quick, Role::Planner, Role::Worker, Role::Coder] {
            for (id, _) in team(role) {
                assert!(model(id).is_some_and(|m| m.tools), "{id}");
            }
        }
    }
}
