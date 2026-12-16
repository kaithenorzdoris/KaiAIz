#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoleLevel {
    Guest,
    User,
    Moderator,
    Admin,
    Owner,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessCheck {
    pub allowed: bool,
    pub required: RoleLevel,
    pub actual: RoleLevel,
}

pub fn require_role(actual: RoleLevel, required: RoleLevel) -> AccessCheck {
    let allowed = actual as u8 >= required as u8;
    AccessCheck {
        allowed,
        required,
        actual,
    }
}

/// Constant-time comparison for API/admin bearer tokens.
pub fn constant_time_token_eq(expected: &str, provided: &str) -> bool {
    let a = expected.as_bytes();
    let b = provided.as_bytes();
    if a.is_empty() || a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}
