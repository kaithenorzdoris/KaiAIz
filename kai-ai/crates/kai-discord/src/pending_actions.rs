use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AiAction {
    Transfer { receiver_id: i64, amount: i64 },
    Deposit { amount: i64 },
    Withdraw { amount: i64 },
}

impl AiAction {
    pub fn validate(&self, owner_id: i64) -> Result<()> {
        if owner_id <= 0 {
            return Err(anyhow!("action owner must be a positive user ID"));
        }

        match self {
            Self::Transfer {
                receiver_id,
                amount,
            } => {
                if *receiver_id <= 0 || *receiver_id == owner_id {
                    return Err(anyhow!("transfer receiver must be another valid user"));
                }
                if *amount <= 0 {
                    return Err(anyhow!("action amount must be positive"));
                }
            }
            Self::Deposit { amount } | Self::Withdraw { amount } => {
                if *amount <= 0 {
                    return Err(anyhow!("action amount must be positive"));
                }
            }
        }

        Ok(())
    }

    pub fn describe(&self) -> String {
        match self {
            Self::Transfer {
                receiver_id,
                amount,
            } => format!("transfer {amount} to user {receiver_id}"),
            Self::Deposit { amount } => format!("deposit {amount} to bank"),
            Self::Withdraw { amount } => format!("withdraw {amount} from bank"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PendingAction {
    pub token: String,
    pub owner_id: i64,
    pub action: AiAction,
    pub created_at: f64,
    expires_at: f64,
}

impl PendingAction {
    pub fn new(
        token: String,
        owner_id: i64,
        action: AiAction,
        created_at: f64,
        expires_at: f64,
    ) -> Self {
        Self {
            token,
            owner_id,
            action,
            created_at,
            expires_at,
        }
    }

    pub fn seconds_remaining(&self) -> u64 {
        (self.expires_at - current_timestamp()).max(0.0) as u64
    }
}

fn current_timestamp() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::AiAction;

    #[test]
    fn proposals_reject_invalid_owners_receivers_and_amounts() {
        assert!(AiAction::Deposit { amount: 1 }.validate(0).is_err());
        assert!(AiAction::Deposit { amount: 0 }.validate(7).is_err());
        assert!(AiAction::Transfer {
            receiver_id: 7,
            amount: 1
        }
        .validate(7)
        .is_err());
    }
}
