use std::{
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use anyhow::{anyhow, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};

pub const MAX_PLAN_STEPS: usize = 10;
pub const MAX_PLANS_PER_USER: usize = 5;
pub const MAX_PLAN_TOTAL: i64 = 500_000_000;
pub const PLAN_TTL: Duration = Duration::from_secs(900);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum PlanAction {
    Transfer { receiver_id: i64, amount: i64 },
    Deposit { amount: i64 },
    Withdraw { amount: i64 },
}

impl PlanAction {
    pub fn amount(&self) -> i64 {
        match self {
            Self::Transfer { amount, .. }
            | Self::Deposit { amount }
            | Self::Withdraw { amount } => *amount,
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Self::Transfer {
                receiver_id,
                amount,
            } => format!("**transfer** {} → <@{receiver_id}>", format_vnd(*amount)),
            Self::Deposit { amount } => format!("**deposit** {}", format_vnd(*amount)),
            Self::Withdraw { amount } => format!("**withdraw** {}", format_vnd(*amount)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanDraft {
    pub title: String,
    pub steps: Vec<PlanAction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanStatus {
    Pending,
    Running,
    Done,
    Failed,
    Cancelled,
    Interrupted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanStepStatus {
    Pending,
    Running,
    Done,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanStep {
    pub action: PlanAction,
    pub status: PlanStepStatus,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    pub token: String,
    pub user_id: i64,
    pub title: String,
    pub steps: Vec<PlanStep>,
    pub status: PlanStatus,
    pub created_at: f64,
    pub total: i64,
}

impl Plan {
    pub fn is_runnable(&self) -> bool {
        self.status == PlanStatus::Pending
            && self
                .steps
                .iter()
                .any(|step| step.status == PlanStepStatus::Pending)
    }

    pub fn render(&self) -> String {
        let steps = self
            .steps
            .iter()
            .enumerate()
            .map(|(index, step)| {
                let marker = match step.status {
                    PlanStepStatus::Pending => "⏳",
                    PlanStepStatus::Running => "▶️",
                    PlanStepStatus::Done => "✅",
                    PlanStepStatus::Failed => "❌",
                    PlanStepStatus::Skipped => "⏭️",
                };
                format!("{}. {marker} {}", index + 1, step.action.describe())
            })
            .collect::<Vec<_>>()
            .join("\n");
        let recovery_note = if self.status == PlanStatus::Interrupted {
            "⚠️ Bot đã dừng giữa lúc chạy; không tự chạy lại để tránh trừ tiền hai lần.\n"
        } else {
            ""
        };
        format!(
            "🗺️ **Lộ trình: {}**\nMã: `{}` • Tổng: **{} VNĐ**\n{}{}",
            self.title,
            self.token,
            format_vnd(self.total),
            recovery_note,
            steps
        )
    }
}

#[derive(Debug, Default)]
pub struct PlanStore {
    plans: HashMap<String, Plan>,
}

impl PlanStore {
    pub fn create(&mut self, user_id: i64, title: &str, actions: Vec<PlanAction>) -> Result<Plan> {
        if user_id <= 0 {
            return Err(anyhow!("chủ lộ trình phải có ID hợp lệ"));
        }
        if actions.is_empty() {
            return Err(anyhow!("lộ trình phải có ít nhất một bước"));
        }
        if actions.len() > MAX_PLAN_STEPS {
            return Err(anyhow!(
                "lộ trình tối đa {MAX_PLAN_STEPS} bước (nhận {})",
                actions.len()
            ));
        }

        let mut total = 0_i64;
        for action in &actions {
            let amount = action.amount();
            if amount <= 0 {
                return Err(anyhow!("số tiền mỗi bước phải lớn hơn 0"));
            }
            if let PlanAction::Transfer { receiver_id, .. } = action {
                if *receiver_id <= 0 || *receiver_id == user_id {
                    return Err(anyhow!("không thể chuyển tiền cho chính mình"));
                }
            }
            total = total
                .checked_add(amount)
                .ok_or_else(|| anyhow!("tổng tiền vượt giới hạn hệ thống"))?;
        }
        if total > MAX_PLAN_TOTAL {
            return Err(anyhow!(
                "tổng {} VNĐ vượt trần {} VNĐ",
                format_vnd(total),
                format_vnd(MAX_PLAN_TOTAL)
            ));
        }

        let now = current_timestamp();
        self.purge_expired(now);
        let mut owned = self
            .plans
            .values()
            .filter(|plan| plan.user_id == user_id && plan.status == PlanStatus::Pending)
            .map(|plan| (plan.created_at, plan.token.clone()))
            .collect::<Vec<_>>();
        owned.sort_by(|(left, _), (right, _)| left.total_cmp(right));
        while owned.len() >= MAX_PLANS_PER_USER {
            let (_, token) = owned.remove(0);
            self.plans.remove(&token);
        }

        let token = self.new_token()?;
        let plan = Plan {
            token: token.clone(),
            user_id,
            title: title
                .chars()
                .take(120)
                .collect::<String>()
                .trim()
                .to_string(),
            steps: actions
                .into_iter()
                .map(|action| PlanStep {
                    action,
                    status: PlanStepStatus::Pending,
                    message: String::new(),
                })
                .collect(),
            status: PlanStatus::Pending,
            created_at: now,
            total,
        };
        let plan = Plan {
            title: if plan.title.is_empty() {
                "Kế hoạch của AI".to_string()
            } else {
                plan.title
            },
            ..plan
        };
        self.plans.insert(token, plan.clone());
        Ok(plan)
    }

    pub fn get(&mut self, user_id: i64, token: &str) -> Option<Plan> {
        let now = current_timestamp();
        let plan = self.plans.get(token)?;
        if plan.user_id != user_id {
            return None;
        }
        if plan.status == PlanStatus::Pending && now - plan.created_at > PLAN_TTL.as_secs_f64() {
            self.plans.remove(token);
            return None;
        }
        self.plans.get(token).cloned()
    }

    pub fn list_for(&mut self, user_id: i64) -> Vec<Plan> {
        self.purge_expired(current_timestamp());
        let mut plans = self
            .plans
            .values()
            .filter(|plan| plan.user_id == user_id)
            .cloned()
            .collect::<Vec<_>>();
        plans.sort_by(|left, right| right.created_at.total_cmp(&left.created_at));
        plans
    }

    pub fn cancel(&mut self, user_id: i64, token: &str) -> bool {
        self.purge_expired(current_timestamp());
        let Some(plan) = self.plans.get_mut(token) else {
            return false;
        };
        if plan.user_id != user_id || plan.status != PlanStatus::Pending {
            return false;
        }
        plan.status = PlanStatus::Cancelled;
        true
    }

    pub fn begin_run(&mut self, user_id: i64, token: &str) -> Result<Plan> {
        self.purge_expired(current_timestamp());
        let plan = self
            .plans
            .get_mut(token)
            .filter(|plan| plan.user_id == user_id)
            .ok_or_else(|| {
                anyhow!("không tìm thấy lộ trình, đã hết hạn hoặc không phải của bạn")
            })?;
        if !plan.is_runnable() {
            return Err(anyhow!("lộ trình không ở trạng thái chờ chạy"));
        }
        plan.status = PlanStatus::Running;
        Ok(plan.clone())
    }

    pub fn set_step_status(
        &mut self,
        token: &str,
        index: usize,
        status: PlanStepStatus,
        message: &str,
    ) -> Result<()> {
        let plan = self
            .plans
            .get_mut(token)
            .ok_or_else(|| anyhow!("không tìm thấy lộ trình đang chạy"))?;
        let step = plan
            .steps
            .get_mut(index)
            .ok_or_else(|| anyhow!("vị trí bước lộ trình không hợp lệ"))?;
        step.status = status;
        step.message = message.chars().take(120).collect();
        Ok(())
    }

    pub fn finish(&mut self, token: &str, status: PlanStatus) -> Result<()> {
        if !matches!(status, PlanStatus::Done | PlanStatus::Failed) {
            return Err(anyhow!("trạng thái kết thúc lộ trình không hợp lệ"));
        }
        let plan = self
            .plans
            .get_mut(token)
            .ok_or_else(|| anyhow!("không tìm thấy lộ trình đang chạy"))?;
        if plan.status != PlanStatus::Running {
            return Err(anyhow!("lộ trình không ở trạng thái đang chạy"));
        }
        plan.status = status;
        Ok(())
    }

    fn purge_expired(&mut self, now: f64) {
        self.plans.retain(|_, plan| match plan.status {
            PlanStatus::Pending => now - plan.created_at <= PLAN_TTL.as_secs_f64(),
            PlanStatus::Running | PlanStatus::Interrupted => true,
            PlanStatus::Done | PlanStatus::Failed | PlanStatus::Cancelled => false,
        });
    }

    fn new_token(&self) -> Result<String> {
        loop {
            let mut bytes = [0_u8; 18];
            getrandom::getrandom(&mut bytes)
                .map_err(|error| anyhow!("secure random plan token generation failed: {error}"))?;
            let token = bytes
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            if !self.plans.contains_key(&token) {
                return Ok(token);
            }
        }
    }
}

fn current_timestamp() -> f64 {
    static LAST_TIMESTAMP_MICROS: AtomicU64 = AtomicU64::new(0);
    let wall_time = Utc::now().timestamp_micros().max(0) as u64;
    let mut previous = LAST_TIMESTAMP_MICROS.load(Ordering::Relaxed);
    loop {
        let next = wall_time.max(previous.saturating_add(1));
        match LAST_TIMESTAMP_MICROS.compare_exchange_weak(
            previous,
            next,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => return next as f64 / 1_000_000.0,
            Err(actual) => previous = actual,
        }
    }
}

pub fn parse_money(text: &str) -> Option<i64> {
    let normalized = text
        .to_lowercase()
        .replace('₫', "")
        .replace("vnd", "")
        .replace('đ', "");
    if contains_negative_amount(&normalized) {
        return None;
    }

    let start = normalized
        .char_indices()
        .find_map(|(index, ch)| ch.is_ascii_digit().then_some(index))?;
    let mut end = start;
    for (offset, ch) in normalized[start..].char_indices() {
        if ch.is_ascii_digit() {
            end = start + offset + ch.len_utf8();
            continue;
        }
        if matches!(ch, '.' | ',') {
            let next_is_digit = normalized[start + offset + ch.len_utf8()..]
                .chars()
                .next()
                .map(|next| next.is_ascii_digit())
                .unwrap_or(false);
            if next_is_digit {
                end = start + offset + ch.len_utf8();
                continue;
            }
        }
        break;
    }
    let raw_number = &normalized[start..end];
    let number = if is_thousands_grouped(raw_number) {
        raw_number.replace('.', "")
    } else {
        raw_number.replace(',', ".")
    };
    let number = number.parse::<f64>().ok()?;
    let suffix = normalized[end..].chars().take(4).collect::<String>();
    let multiplier = if has_suffix_unit(&suffix, "k") || has_suffix_unit(&suffix, "t") {
        1_000.0
    } else if normalized.contains("triệu")
        || normalized.contains("trieu")
        || has_suffix_unit(&suffix, "tr")
    {
        1_000_000.0
    } else if normalized.contains("nghìn")
        || normalized.contains("nghin")
        || has_suffix_unit(&suffix, "ng")
    {
        1_000.0
    } else {
        1.0
    };
    let value = number * multiplier;
    if !value.is_finite() || value < 1.0 || value > i64::MAX as f64 {
        return None;
    }
    Some(value as i64)
}

pub fn mentions_action(text: &str) -> bool {
    let text = text.to_lowercase();
    [
        "chuyen", "chuyển", "gui", "gửi", "nap", "nạp", "rut", "rút", "transfer", "deposit",
        "withdraw",
    ]
    .iter()
    .any(|keyword| text.contains(keyword))
}

pub fn mentions_plan(text: &str) -> bool {
    let text = text.to_lowercase();
    [
        "ke hoach",
        "kế hoach",
        "lộ trình",
        "lo trinh",
        "roadmap",
        "hang thang",
        "hàng tháng",
        "moi thang",
        "mỗi tháng",
        "tu dong",
        "tự động",
        "hang ngay",
        "hàng ngày",
    ]
    .iter()
    .any(|keyword| text.contains(keyword))
}

pub fn draft_plan_from_text(
    text: &str,
    user_id: i64,
    mentioned_user_ids: &[i64],
) -> Option<PlanDraft> {
    if user_id <= 0 {
        return None;
    }
    let target = mentioned_user_ids
        .iter()
        .copied()
        .find(|mentioned| *mentioned > 0 && *mentioned != user_id);
    let mut steps = Vec::new();
    let mut titles = Vec::new();

    for clause in split_clauses(text) {
        let Some(amount) = parse_money(&clause) else {
            continue;
        };
        if !mentions_action(&clause) {
            continue;
        }

        let lower = clause.to_lowercase();
        if contains_action_word(&lower, &["rut", "rút", "withdraw"]) {
            steps.push(PlanAction::Withdraw { amount });
            titles.push(format!("Rút {}", format_vnd(amount)));
            continue;
        }
        if let Some(receiver_id) = target.filter(|_| wants_person(&lower)) {
            steps.push(PlanAction::Transfer {
                receiver_id,
                amount,
            });
            titles.push(format!("Chuyển {}", format_vnd(amount)));
            continue;
        }
        steps.push(PlanAction::Deposit { amount });
        titles.push(format!("Gửi {}", format_vnd(amount)));
    }

    if steps.is_empty() {
        return None;
    }
    let title = titles.join(" + ");
    Some(PlanDraft {
        title: title.chars().take(120).collect(),
        steps,
    })
}

fn contains_negative_amount(text: &str) -> bool {
    let chars = text.char_indices().collect::<Vec<_>>();
    for (index, (byte_index, ch)) in chars.iter().enumerate() {
        if *ch != '-' {
            continue;
        }
        let previous_is_word = index
            .checked_sub(1)
            .and_then(|previous| chars.get(previous))
            .map(|(_, previous)| is_word_char(*previous))
            .unwrap_or(false);
        if previous_is_word {
            continue;
        }
        let suffix = text[*byte_index + 1..].trim_start();
        if suffix.chars().next().map(|next| next.is_ascii_digit()) == Some(true) {
            return true;
        }
    }
    false
}

fn is_thousands_grouped(number: &str) -> bool {
    let groups = number.split('.').collect::<Vec<_>>();
    groups.len() > 1
        && (1..=3).contains(&groups[0].len())
        && groups[0].bytes().all(|byte| byte.is_ascii_digit())
        && groups[1..]
            .iter()
            .all(|group| group.len() == 3 && group.bytes().all(|byte| byte.is_ascii_digit()))
}

fn has_suffix_unit(suffix: &str, unit: &str) -> bool {
    let trimmed = suffix.trim_start();
    let Some(rest) = trimmed.strip_prefix(unit) else {
        return false;
    };
    rest.chars()
        .next()
        .map(|ch| !is_word_char(ch))
        .unwrap_or(true)
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn split_clauses(text: &str) -> Vec<String> {
    const WORD_SEPARATORS: &[&str] = &[
        "sau đó",
        "sau do",
        "cuối cùng",
        "cuoi cung",
        "và",
        "vậy",
        "va",
        "vay",
        "rồi",
        "roi",
        "then",
        "tiếp",
    ];
    let lower = text.to_lowercase();
    let mut clauses = Vec::new();
    let mut clause_start = 0;
    let mut cursor = 0;

    while cursor < lower.len() {
        let Some(ch) = lower[cursor..].chars().next() else {
            break;
        };
        let mut delimiter_end = None;
        match ch {
            ',' | ';' | '\n' => delimiter_end = Some(cursor + ch.len_utf8()),
            '.' => {
                let previous_is_digit = lower[..cursor]
                    .chars()
                    .next_back()
                    .map(|previous| previous.is_ascii_digit())
                    .unwrap_or(false);
                let next_is_digit = lower[cursor + 1..]
                    .chars()
                    .next()
                    .map(|next| next.is_ascii_digit())
                    .unwrap_or(false);
                if !(previous_is_digit && next_is_digit) {
                    delimiter_end = Some(cursor + 1);
                }
            }
            _ => {
                for separator in WORD_SEPARATORS {
                    if lower[cursor..].starts_with(separator)
                        && word_boundary_before(&lower, cursor)
                        && word_boundary_after(&lower, cursor + separator.len())
                    {
                        delimiter_end = Some(cursor + separator.len());
                        break;
                    }
                }
            }
        }

        if let Some(end) = delimiter_end {
            let clause = lower[clause_start..cursor]
                .trim_matches(|ch: char| ch.is_whitespace() || matches!(ch, ',' | ';' | '.'));
            if !clause.is_empty() {
                clauses.push(clause.to_string());
            }
            clause_start = end;
            cursor = end;
        } else {
            cursor += ch.len_utf8();
        }
    }

    let tail = lower[clause_start..]
        .trim_matches(|ch: char| ch.is_whitespace() || matches!(ch, ',' | ';' | '.'));
    if !tail.is_empty() {
        clauses.push(tail.to_string());
    }
    clauses
}

fn word_boundary_before(text: &str, byte_index: usize) -> bool {
    text[..byte_index]
        .chars()
        .next_back()
        .map(|ch| !is_word_char(ch))
        .unwrap_or(true)
}

fn word_boundary_after(text: &str, byte_index: usize) -> bool {
    text[byte_index..]
        .chars()
        .next()
        .map(|ch| !is_word_char(ch))
        .unwrap_or(true)
}

fn contains_action_word(text: &str, words: &[&str]) -> bool {
    text.split(|ch: char| !is_word_char(ch))
        .any(|word| words.contains(&word))
}

fn wants_person(text: &str) -> bool {
    text.split(|ch: char| !is_word_char(ch))
        .any(|word| matches!(word, "cho" | "toi" | "tôi" | "den" | "đến"))
}

fn format_vnd(amount: i64) -> String {
    let digits = amount.to_string();
    let mut formatted = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            formatted.push('.');
        }
        formatted.push(digit);
    }
    formatted
}

#[cfg(test)]
mod tests {
    use super::{
        draft_plan_from_text, mentions_action, mentions_plan, parse_money, PlanAction, PlanStatus,
        PlanStepStatus, PlanStore, MAX_PLAN_STEPS, MAX_PLAN_TOTAL,
    };
    use chrono::Utc;

    #[test]
    fn parses_supported_vietnamese_money_formats_and_rejects_invalid_values() {
        for (text, expected) in [
            ("gui 500000", 500_000),
            ("gửi 500.000 đ", 500_000),
            ("gửi 2 triệu", 2_000_000),
            ("nap 1,5 triệu", 1_500_000),
            ("gửi 20k", 20_000),
            ("gửi 300 nghìn", 300_000),
        ] {
            assert_eq!(parse_money(text), Some(expected), "{text}");
        }
        assert_eq!(parse_money("xin chào"), None);
        assert_eq!(parse_money("gửi 0 đ"), None);
        assert_eq!(parse_money("gửi -5"), None);
        assert_eq!(parse_money("gửi 999999999999999999999999"), None);
    }

    #[test]
    fn recognizes_action_and_plan_intent_keywords() {
        assert!(mentions_action("gửi tiền cho bạn"));
        assert!(!mentions_action("bạn khoẻ không"));
        assert!(mentions_plan("lập lộ trình tháng này"));
        assert!(!mentions_plan("hôm nay thời tiết sao"));
    }

    #[test]
    fn drafts_owner_scoped_transfer_deposit_withdraw_and_multiple_steps() {
        let plan = draft_plan_from_text(
            "gửi 2 triệu vào ngân hàng và chuyển 500k cho <@42> vào ngày 1 hàng tháng",
            1,
            &[42],
        )
        .unwrap();
        assert_eq!(
            plan.steps,
            vec![
                PlanAction::Deposit { amount: 2_000_000 },
                PlanAction::Transfer {
                    receiver_id: 42,
                    amount: 500_000,
                },
            ]
        );
        assert!(plan.title.contains("2.000.000"));
        assert!(plan.title.contains("500.000"));

        assert_eq!(
            draft_plan_from_text("rút 1 triệu về ví", 1, &[])
                .unwrap()
                .steps,
            vec![PlanAction::Withdraw { amount: 1_000_000 }]
        );
    }

    #[test]
    fn parser_ignores_noise_and_self_mentions_and_keeps_thousands_periods() {
        let draft = draft_plan_from_text("gửi 500.000 đ cho <@1> nhé, cảm ơn", 1, &[1]).unwrap();
        assert_eq!(draft.steps, vec![PlanAction::Deposit { amount: 500_000 }]);
        assert!(draft_plan_from_text("hôm nay ăn gì", 1, &[]).is_none());
        assert!(draft_plan_from_text("gửi tiền nhé", 1, &[]).is_none());
    }

    #[test]
    fn plan_store_enforces_owner_limits_and_single_execution() {
        let mut store = PlanStore::default();
        let plan = store
            .create(
                7,
                "monthly savings",
                vec![
                    PlanAction::Deposit { amount: 100 },
                    PlanAction::Transfer {
                        receiver_id: 8,
                        amount: 25,
                    },
                ],
            )
            .unwrap();
        assert_eq!(plan.total, 125);
        assert!(store.get(8, &plan.token).is_none());
        assert!(!store.cancel(8, &plan.token));

        assert_eq!(
            store.begin_run(7, &plan.token).unwrap().status,
            PlanStatus::Running
        );
        store
            .set_step_status(&plan.token, 0, PlanStepStatus::Done, "done")
            .unwrap();
        store
            .set_step_status(&plan.token, 1, PlanStepStatus::Done, "done")
            .unwrap();
        store.finish(&plan.token, PlanStatus::Done).unwrap();
        assert!(store.begin_run(7, &plan.token).is_err());
    }

    #[test]
    fn plan_store_rejects_unbounded_or_unsafe_plans_and_caps_pending_count() {
        let mut store = PlanStore::default();
        assert!(store.create(7, "empty", vec![]).is_err());
        assert!(store
            .create(
                7,
                "self transfer",
                vec![PlanAction::Transfer {
                    receiver_id: 7,
                    amount: 1,
                }],
            )
            .is_err());
        assert!(store
            .create(
                7,
                "too much",
                vec![PlanAction::Deposit {
                    amount: MAX_PLAN_TOTAL + 1,
                }],
            )
            .is_err());
        assert!(store
            .create(
                7,
                "too many steps",
                vec![PlanAction::Deposit { amount: 1 }; MAX_PLAN_STEPS + 1],
            )
            .is_err());

        let plans = (0..6)
            .map(|index| {
                store
                    .create(
                        7,
                        &format!("plan {index}"),
                        vec![PlanAction::Deposit { amount: 1 }],
                    )
                    .unwrap()
            })
            .collect::<Vec<_>>();
        assert!(store.get(7, &plans[0].token).is_none());
        assert_eq!(store.list_for(7).len(), 5);
    }

    #[test]
    fn plan_store_expires_old_pending_plans() {
        let mut store = PlanStore::default();
        let plan = store
            .create(7, "expires", vec![PlanAction::Deposit { amount: 1 }])
            .unwrap();
        store.plans.get_mut(&plan.token).unwrap().created_at =
            Utc::now().timestamp() as f64 - super::PLAN_TTL.as_secs_f64() - 1.0;

        assert!(store.get(7, &plan.token).is_none());
    }
}
