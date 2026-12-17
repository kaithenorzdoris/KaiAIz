#![forbid(unsafe_code)]

use std::{env, fmt, fs, path::Path};

use kai_core::KaiResult;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct AppConfig {
    pub discord_token: String,
    pub bot_owner_id: u64,
    pub bot_owner_ids: Vec<u64>,
    pub command_prefixes: Vec<String>,
    pub openai_api_key: Option<String>,
    pub openai_model: Option<String>,
    pub openai_image_model: Option<String>,
    pub gemini_api_key: Option<String>,
    pub gemini_model: Option<String>,
    pub ai_concurrency: usize,
    pub ai_user_token_budget: u64,
    pub ai_global_token_budget: u64,
    pub ai_budget_window: f64,
    pub data_dir: String,
    pub port: u16,
    pub web_host: String,
    pub web_enabled: bool,
    pub scheduler_enabled: bool,
    pub discord_oauth_client_id: Option<String>,
    pub discord_oauth_client_secret: Option<String>,
    pub discord_oauth_redirect_uri: Option<String>,
    pub dashboard_admin_token: Option<String>,
    pub sync_guild_id: Option<u64>,
    pub sync_global_commands: bool,
}

impl AppConfig {
    /// Returns true if the given Discord user ID is configured as a bot owner.
    pub fn is_owner(&self, user_id: u64) -> bool {
        (self.bot_owner_id != 0 && self.bot_owner_id == user_id)
            || self.bot_owner_ids.contains(&user_id)
    }
}

/// Loads key=value pairs from `.env` or `../.env` without overriding existing env vars.
pub fn load_dotenv_if_present() {
    for candidate in [".env", "../.env"] {
        let path = Path::new(candidate);
        if let Ok(content) = fs::read_to_string(path) {
            for raw_line in content.lines() {
                let line = raw_line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let line = line.strip_prefix("export ").unwrap_or(line).trim();
                let Some((key, value)) = line.split_once('=') else {
                    continue;
                };
                let key = key.trim();
                if key.is_empty() || env::var_os(key).is_some() {
                    continue;
                }
                let mut value = value.trim();
                if (value.starts_with('"') && value.ends_with('"') && value.len() >= 2)
                    || (value.starts_with('\'') && value.ends_with('\'') && value.len() >= 2)
                {
                    value = &value[1..value.len() - 1];
                }
                env::set_var(key, value);
            }
            break;
        }
    }
}

impl fmt::Debug for AppConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AppConfig")
            .field("discord_token_configured", &!self.discord_token.is_empty())
            .field("bot_owner_id", &self.bot_owner_id)
            .field("command_prefixes", &self.command_prefixes)
            .field(
                "openai_api_key_configured",
                &self
                    .openai_api_key
                    .as_ref()
                    .is_some_and(|key| !key.is_empty()),
            )
            .field("openai_model", &self.openai_model)
            .field("openai_image_model", &self.openai_image_model)
            .field(
                "gemini_api_key_configured",
                &self
                    .gemini_api_key
                    .as_ref()
                    .is_some_and(|key| !key.is_empty()),
            )
            .field("gemini_model", &self.gemini_model)
            .field("ai_concurrency", &self.ai_concurrency)
            .field("ai_user_token_budget", &self.ai_user_token_budget)
            .field("ai_global_token_budget", &self.ai_global_token_budget)
            .field("ai_budget_window", &self.ai_budget_window)
            .field("data_dir", &self.data_dir)
            .field("port", &self.port)
            .field(
                "dashboard_admin_token_configured",
                &self
                    .dashboard_admin_token
                    .as_ref()
                    .is_some_and(|token| !token.is_empty()),
            )
            .field("sync_guild_id", &self.sync_guild_id)
            .field("sync_global_commands", &self.sync_global_commands)
            .finish()
    }
}

impl AppConfig {
    pub fn from_env() -> KaiResult<Self> {
        load_dotenv_if_present();
        let data_dir = env::var("KAI_DATA_DIR")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "./data".to_string());
        let port = env::var("PORT")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "8080".to_string())
            .trim()
            .parse::<u16>()
            .map_err(|_| kai_core::KaiError::Config("PORT must be a valid port".to_string()))?;

        let bot_owner_id = env::var("BOT_OWNER_ID")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "0".to_string())
            .trim()
            .parse::<u64>()
            .map_err(|_| kai_core::KaiError::Config("BOT_OWNER_ID must be numeric".to_string()))?;

        let mut bot_owner_ids = Vec::new();
        if bot_owner_id != 0 {
            bot_owner_ids.push(bot_owner_id);
        }
        if let Ok(raw_ids) = env::var("BOT_OWNER_IDS") {
            for part in raw_ids.replace([';', ' '], ",").split(',') {
                let part = part.trim();
                if part.is_empty() {
                    continue;
                }
                if let Ok(id) = part.parse::<u64>() {
                    if id != 0 && !bot_owner_ids.contains(&id) {
                        bot_owner_ids.push(id);
                    }
                }
            }
        }

        let ai_concurrency = env::var("AI_CONCURRENCY")
            .ok()
            .and_then(|value| value.trim().parse::<usize>().ok())
            .unwrap_or(3)
            .clamp(1, 8);
        let ai_user_token_budget = env::var("AI_USER_TOKEN_BUDGET")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(40_000)
            .max(1_000);
        let ai_global_token_budget = env::var("AI_GLOBAL_TOKEN_BUDGET")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(4_000_000)
            .max(10_000);
        let ai_budget_window = env::var("AI_BUDGET_WINDOW")
            .ok()
            .and_then(|value| value.trim().parse::<f64>().ok())
            .filter(|value| value.is_finite())
            .unwrap_or(3_600.0)
            .max(60.0);

        let prefixes = env::var("COMMAND_PREFIXES")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "!,.,?".to_string())
            .split(',')
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToString::to_string)
            .collect::<Vec<_>>();

        let sync_guild_id = env::var("SYNC_GUILD_ID")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .map(|value| value.trim().parse::<u64>())
            .transpose()
            .map_err(|_| kai_core::KaiError::Config("SYNC_GUILD_ID must be numeric".to_string()))?;
        if sync_guild_id == Some(0) {
            return Err(kai_core::KaiError::Config(
                "SYNC_GUILD_ID must be greater than zero".to_string(),
            ));
        }

        let sync_global_commands = match env::var("SYNC_GLOBAL_COMMANDS") {
            Ok(value) if value.trim().is_empty() => false,
            Ok(value) if value.trim().eq_ignore_ascii_case("true") => true,
            Ok(value) if value.trim().eq_ignore_ascii_case("false") => false,
            Ok(_) => {
                return Err(kai_core::KaiError::Config(
                    "SYNC_GLOBAL_COMMANDS must be true or false".to_string(),
                ))
            }
            Err(_) => false,
        };

        let web_host = env::var("WEB_HOST")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "0.0.0.0".to_string());
        let web_enabled = env::var("WEB_ENABLED")
            .map(|value| {
                !matches!(
                    value.trim().to_ascii_lowercase().as_str(),
                    "0" | "false" | "no" | "off"
                )
            })
            .unwrap_or(true);
        let scheduler_enabled = env::var("SCHEDULER_ENABLED")
            .map(|value| {
                !matches!(
                    value.trim().to_ascii_lowercase().as_str(),
                    "0" | "false" | "no" | "off"
                )
            })
            .unwrap_or(true);

        let discord_token = env::var("DISCORD_TOKEN")
            .map(|value| value.trim().to_string())
            .map_err(|_| kai_core::KaiError::Config("DISCORD_TOKEN is required".to_string()))?;
        if discord_token.is_empty() {
            return Err(kai_core::KaiError::Config(
                "DISCORD_TOKEN is required".to_string(),
            ));
        }

        let dashboard_admin_token = env::var("DASHBOARD_ADMIN_TOKEN")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        validate_admin_token(dashboard_admin_token.as_deref())?;

        Ok(Self {
            discord_token,
            bot_owner_id,
            bot_owner_ids,
            command_prefixes: prefixes,
            openai_api_key: env::var("OPENAI_API_KEY")
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            openai_model: env::var("OPENAI_MODEL")
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            openai_image_model: env::var("OPENAI_IMAGE_MODEL")
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            gemini_api_key: env::var("GEMINI_API_KEY")
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            gemini_model: env::var("GEMINI_MODEL")
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            ai_concurrency,
            ai_user_token_budget,
            ai_global_token_budget,
            ai_budget_window,
            data_dir,
            port,
            web_host,
            web_enabled,
            scheduler_enabled,
            dashboard_admin_token,
            discord_oauth_client_id: env::var("DISCORD_OAUTH_CLIENT_ID")
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            discord_oauth_client_secret: env::var("DISCORD_OAUTH_CLIENT_SECRET")
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            discord_oauth_redirect_uri: env::var("DISCORD_OAUTH_REDIRECT_URI")
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            sync_guild_id,
            sync_global_commands,
        })
    }
}

/// Token admin (nếu có) phải đủ dài và không phải giá trị mặc định/ví dụ; cấu hình yếu thì từ chối khởi động.
pub fn validate_admin_token(token: Option<&str>) -> KaiResult<()> {
    const WEAK: [&str; 7] = [
        "change-me",
        "changeme",
        "super-secret-admin-token",
        "admin",
        "password",
        "token",
        "secret",
    ];
    let Some(token) = token else {
        return Ok(());
    };
    if token.chars().count() < 32 || WEAK.iter().any(|w| token.eq_ignore_ascii_case(w)) {
        return Err(kai_core::KaiError::Config(
            "DASHBOARD_ADMIN_TOKEN phải dài tối thiểu 32 ký tự và không dùng giá trị mặc định (tạo bằng: openssl rand -hex 32)".to_string(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{validate_admin_token, AppConfig};
    use std::env;

    #[test]
    fn debug_output_redacts_provider_and_discord_secrets() {
        let config = AppConfig {
            discord_token: "private-discord-token".to_string(),
            openai_api_key: Some("private-openai-key".to_string()),
            gemini_api_key: Some("private-gemini-key".to_string()),
            ..Default::default()
        };
        let output = format!("{config:?}");
        assert!(output.contains("discord_token_configured: true"));
        assert!(output.contains("openai_api_key_configured: true"));
        assert!(output.contains("gemini_api_key_configured: true"));
        assert!(!output.contains("private-discord-token"));
        assert!(!output.contains("private-openai-key"));
        assert!(!output.contains("private-gemini-key"));
    }

    #[test]
    fn parses_common_runtime_values() {
        env::set_var("DISCORD_TOKEN", "test-token");
        env::set_var("COMMAND_PREFIXES", "!,? ");
        env::set_var("PORT", "8081");
        env::set_var("BOT_OWNER_ID", "123");
        env::set_var("OPENAI_MODEL", "gpt-test");
        env::set_var("GEMINI_MODEL", "gemini-test");
        env::set_var("AI_CONCURRENCY", "5");
        env::set_var("AI_USER_TOKEN_BUDGET", "50000");
        env::set_var("AI_GLOBAL_TOKEN_BUDGET", "5000000");
        env::set_var("AI_BUDGET_WINDOW", "7200");
        env::set_var("SYNC_GUILD_ID", "456");
        env::set_var("SYNC_GLOBAL_COMMANDS", "false");
        env::set_var("KAI_DATA_DIR", "./tmp-data");

        env::set_var("SYNC_GUILD_ID", "0");
        assert!(AppConfig::from_env().is_err());
        env::set_var("SYNC_GUILD_ID", "456");

        let cfg = AppConfig::from_env().expect("config should parse");

        assert_eq!(cfg.discord_token, "test-token");
        assert_eq!(cfg.port, 8081);
        assert_eq!(cfg.bot_owner_id, 123);
        assert_eq!(cfg.openai_model.as_deref(), Some("gpt-test"));
        assert_eq!(cfg.gemini_model.as_deref(), Some("gemini-test"));
        assert_eq!(cfg.ai_concurrency, 5);
        assert_eq!(cfg.ai_user_token_budget, 50_000);
        assert_eq!(cfg.ai_global_token_budget, 5_000_000);
        assert_eq!(cfg.ai_budget_window, 7_200.0);
        assert_eq!(cfg.sync_guild_id, Some(456));
        assert!(!cfg.sync_global_commands);
        assert_eq!(cfg.command_prefixes, vec!["!", "?"]);

        env::set_var("AI_CONCURRENCY", "not-a-number");
        assert_eq!(AppConfig::from_env().unwrap().ai_concurrency, 3);
        env::set_var("AI_CONCURRENCY", "99");
        assert_eq!(AppConfig::from_env().unwrap().ai_concurrency, 8);
        env::set_var("AI_CONCURRENCY", "0");
        assert_eq!(AppConfig::from_env().unwrap().ai_concurrency, 1);
        env::set_var("AI_CONCURRENCY", "5");
        env::set_var("AI_USER_TOKEN_BUDGET", "not-a-number");
        assert_eq!(AppConfig::from_env().unwrap().ai_user_token_budget, 40_000);
        env::set_var("AI_USER_TOKEN_BUDGET", "1");
        assert_eq!(AppConfig::from_env().unwrap().ai_user_token_budget, 1_000);
        env::set_var("AI_USER_TOKEN_BUDGET", "50000");
        env::set_var("AI_GLOBAL_TOKEN_BUDGET", "not-a-number");
        assert_eq!(
            AppConfig::from_env().unwrap().ai_global_token_budget,
            4_000_000
        );
        env::set_var("AI_GLOBAL_TOKEN_BUDGET", "5000000");
        env::set_var("AI_BUDGET_WINDOW", "NaN");
        assert_eq!(AppConfig::from_env().unwrap().ai_budget_window, 3_600.0);
        env::set_var("AI_BUDGET_WINDOW", "30");
        assert_eq!(AppConfig::from_env().unwrap().ai_budget_window, 60.0);

        env::remove_var("DISCORD_TOKEN");
        env::remove_var("COMMAND_PREFIXES");
        env::remove_var("PORT");
        env::remove_var("BOT_OWNER_ID");
        env::remove_var("OPENAI_MODEL");
        env::remove_var("GEMINI_MODEL");
        env::remove_var("AI_CONCURRENCY");
        env::remove_var("AI_USER_TOKEN_BUDGET");
        env::remove_var("AI_GLOBAL_TOKEN_BUDGET");
        env::remove_var("AI_BUDGET_WINDOW");
        env::remove_var("SYNC_GUILD_ID");
        env::remove_var("SYNC_GLOBAL_COMMANDS");
        env::remove_var("KAI_DATA_DIR");
    }

    #[test]
    fn admin_token_must_be_strong_when_configured() {
        assert!(validate_admin_token(None).is_ok());
        assert!(validate_admin_token(Some("short")).is_err());
        assert!(validate_admin_token(Some("change-me")).is_err());
        assert!(validate_admin_token(Some(&"a".repeat(31))).is_err());
        assert!(validate_admin_token(Some(&"a".repeat(32))).is_ok());
        assert!(validate_admin_token(Some("0123456789abcdef0123456789abcdef")).is_ok());
    }
}
