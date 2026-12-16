use kai_security::{contains_secret_like, inspect_prompt, redact_secrets};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafetyEvaluation {
    pub safe: bool,
    pub sanitized_text: String,
    pub reasons: Vec<String>,
}

pub fn evaluate_prompt(prompt: &str) -> SafetyEvaluation {
    let signal = inspect_prompt(prompt);
    let sanitized = redact_secrets(prompt);
    let safe = signal.safe && !contains_secret_like(&sanitized);
    SafetyEvaluation {
        safe,
        sanitized_text: sanitized,
        reasons: signal.reasons,
    }
}
