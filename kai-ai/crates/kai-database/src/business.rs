use anyhow::{anyhow, Result};
use chrono::{Local, TimeZone};
use sqlx::{FromRow, Row, SqlitePool};

use crate::python_random::PythonRandom;
use crate::repositories::AtomicBalanceRepository;

pub const BANKRUPT_DAYS: i64 = 3;
pub const IPO_BONUS_NUMERATOR: i64 = 115;
pub const IPO_MIN_CAPITAL: i64 = 5_000_000_000;
pub const TAKEOVER_PCT: f64 = 0.51;
pub const SAVINGS_INTEREST_TAX: f64 = 0.05;
pub const SAVINGS_TAX_THRESHOLD: i64 = 1_000_000_000;
pub const DEBT_MAX_PCT_NUMERATOR: i64 = 6_000;
pub const DEBT_MAX_AMOUNT: i64 = 50_000_000_000;
pub const LEND_POOL_SEED: i64 = 500_000_000_000;
pub const DEBT_TERM_DAYS: i64 = 30;
pub const DEBT_DAILY_RATE_NUMERATOR: i64 = 15;
pub const DEBT_OVERDUE_DAILY_NUMERATOR: i64 = 20;
pub const RATE_DENOMINATOR: i64 = 10_000;
pub const MIN_BUSINESS_CAPITAL: i64 = 500_000_000;
pub const CORPORATE_TAX_NUMERATOR: i64 = 2_000;
pub const COMPANY_FOUNDING_COST_MIN: i64 = 500_000_000;
pub const COMPANY_FOUNDING_COST_MAX: i64 = 2_000_000_000;
pub const NPC_BUYBACK_DISCOUNT_PCT: i64 = 35;
pub const SHARE_TRADE_TAX_PCT: i64 = 5;
pub const ESOP_MAX_PCT: f64 = 0.10;
pub const BID_HOLD_DAYS: i64 = 2;
pub const BID_MIN_PREMIUM_NUMERATOR: i64 = 110;
pub const INDUSTRY_CATALOG: &[(&str, &str, f64, f64, f64)] = &[
    ("congnghe", "Technology and software", 0.012, 0.35, 0.30),
    ("nganhang", "Banking and finance", 0.009, 0.30, 0.18),
    ("batdongsan", "Real estate", 0.007, 0.45, 0.22),
    ("yte", "Healthcare and pharmaceuticals", 0.011, 0.40, 0.25),
    (
        "giaothong",
        "Transportation and logistics",
        0.008,
        0.42,
        0.28,
    ),
    ("nongsan", "Agriculture and food", 0.006, 0.50, 0.35),
    ("giaoduc", "Education and training", 0.008, 0.35, 0.15),
    ("dichvu", "Services and consulting", 0.010, 0.25, 0.12),
];

#[derive(Debug, Clone, FromRow, PartialEq, Eq)]
pub struct BusinessCompany {
    pub id: i64,
    pub name: String,
    pub owner_id: i64,
    pub total_shares: i64,
    pub price_per_share: i64,
    pub cash: i64,
}

#[derive(Debug, Clone, FromRow, PartialEq, Eq)]
pub struct BusinessStaff {
    pub user_id: i64,
    pub role: String,
    pub salary: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedCompany {
    pub company: BusinessCompany,
    pub founding_cost: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyInvestment {
    pub company: String,
    pub shares: i64,
    pub cost: i64,
    pub new_owner: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyDividend {
    pub company: String,
    pub holder_count: usize,
    pub distributed: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanySale {
    pub company: String,
    pub buyer_id: i64,
    pub price: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpcSale {
    pub company: String,
    pub shares: i64,
    pub price_per_share: i64,
    pub gross: i64,
    pub tax: i64,
    pub payout: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyBoard {
    pub company: String,
    pub owner_id: i64,
    pub chair_id: Option<i64>,
    pub holders: Vec<(i64, i64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyElection {
    pub company: String,
    pub leader: Option<(i64, i64)>,
    pub tally: Vec<(i64, i64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyOverview {
    pub company: String,
    pub owner_id: i64,
    pub total_shares: i64,
    pub price_per_share: i64,
    pub cash: i64,
    pub industry: String,
    pub reputation: i64,
    pub tax_paid: i64,
    pub total_earned: i64,
    pub staff_count: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DebtInterestResult {
    interest: i64,
    paid: i64,
    cash: i64,
}

#[derive(Debug, Clone, FromRow, PartialEq)]
pub struct BusinessContract {
    pub kind: String,
    pub until: f64,
    pub cost: i64,
}

#[derive(Debug, Clone, FromRow, PartialEq, Eq)]
pub struct BusinessDebt {
    pub amount: i64,
    pub daily_pay: i64,
    pub days_left: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusinessDayReport {
    pub company: String,
    pub industry: String,
    pub capital: i64,
    pub revenue: i64,
    pub operating_cost: i64,
    pub payroll: i64,
    pub tax: i64,
    pub profit: i64,
    pub cash: i64,
    pub debt_interest: i64,
    pub debt_payment: i64,
    pub remaining_debt: i64,
    pub price_change: Option<(i64, i64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankruptcyStatus {
    pub company: String,
    pub loss_streak: i64,
    pub holders: i64,
    pub bankrupt: bool,
}

#[derive(Debug, Clone, FromRow, PartialEq, Eq)]
pub struct FinancialReport {
    pub company: String,
    pub total_shares: i64,
    pub price_per_share: i64,
    pub cash: i64,
    pub runs: i64,
    pub revenue: i64,
    pub cost: i64,
    pub profit: i64,
    pub tax: i64,
    pub debt: i64,
    pub days_left: i64,
    pub payroll: i64,
}

#[derive(Debug, Clone)]
pub struct BusinessRepository {
    pool: SqlitePool,
}

impl BusinessRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn ensure_schema(&self) -> Result<()> {
        ensure_business_schema(&self.pool).await
    }

    pub async fn company(&self, name: &str) -> Result<Option<BusinessCompany>> {
        sqlx::query_as::<_, BusinessCompany>(
            "SELECT id, name, owner_id, total_shares, price_per_share, cash
             FROM companies WHERE lower(name)=lower(?)",
        )
        .bind(name.trim())
        .fetch_optional(&self.pool)
        .await
        .map_err(Into::into)
    }

    pub async fn create_company(
        &self,
        owner_id: i64,
        name: &str,
        wallet_balance: i64,
        now: f64,
    ) -> Result<CreatedCompany> {
        let name = name.trim();
        let name_length = name.chars().count();
        if !(3..=40).contains(&name_length) {
            return Err(anyhow!("company name must be 3 to 40 characters"));
        }
        if !now.is_finite() || now < 0.0 {
            return Err(anyhow!("company timestamp must be finite and nonnegative"));
        }
        let founding_cost = company_founding_cost(now)?;
        if wallet_balance < founding_cost {
            return Err(anyhow!("wallet has insufficient funds for company capital"));
        }
        let price_per_share = (founding_cost / 1_000).max(1_000);
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let exists: Option<i64> =
            sqlx::query_scalar("SELECT 1 FROM companies WHERE lower(name)=lower(?)")
                .bind(name)
                .fetch_optional(&mut *tx)
                .await?;
        if exists.is_some() {
            return Err(anyhow!("company name already exists"));
        }
        let debit = AtomicBalanceRepository::apply_delta(
            &mut tx,
            owner_id,
            -founding_cost,
            "company_create",
            "founding cost",
            Some(&format!("company-create-{owner_id}-{name}")),
        )
        .await;
        if debit.is_err() {
            return Err(anyhow!("wallet has insufficient funds for company capital"));
        }
        let inserted = sqlx::query(
            "INSERT INTO companies(name,owner_id,total_shares,price_per_share,cash,created_at)
             VALUES(?,?,1000,?,?,?)",
        )
        .bind(name)
        .bind(owner_id)
        .bind(price_per_share)
        .bind(founding_cost)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        let company_id = inserted.last_insert_rowid();
        sqlx::query("INSERT INTO shares(user_id,company_id,amount) VALUES(?,?,1000)")
            .bind(owner_id)
            .bind(company_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(CreatedCompany {
            company: BusinessCompany {
                id: company_id,
                name: name.to_string(),
                owner_id,
                total_shares: 1_000,
                price_per_share,
                cash: founding_cost,
            },
            founding_cost,
        })
    }

    pub async fn set_industry(
        &self,
        owner_id: i64,
        company_name: &str,
        industry: &str,
        now: f64,
    ) -> Result<String> {
        let industry = industry.trim().to_ascii_lowercase();
        if !is_supported_industry(&industry) {
            return Err(anyhow!("unknown industry '{industry}'"));
        }
        if !now.is_finite() || now < 0.0 {
            return Err(anyhow!("industry timestamp must be finite and nonnegative"));
        }
        let today = (now / 86_400.0).floor() as i64;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let company = company_in_tx(&mut tx, company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        require_owner(&company, owner_id, "change the industry")?;
        let last_tick: Option<f64> =
            sqlx::query_scalar("SELECT last_tick FROM biz_meta WHERE company_id=?")
                .bind(company.id)
                .fetch_optional(&mut *tx)
                .await?;
        if last_tick
            .filter(|value| value.is_finite())
            .is_some_and(|value| (value / 86_400.0).floor() as i64 == today)
        {
            return Err(anyhow!("company already ran business today"));
        }
        sqlx::query(
            "INSERT OR IGNORE INTO biz_meta(company_id,industry,created_at)
             VALUES(?,'dichvu',?)",
        )
        .bind(company.id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE biz_meta SET industry=? WHERE company_id=?")
            .bind(&industry)
            .bind(company.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(industry)
    }

    pub async fn hire(
        &self,
        owner_id: i64,
        company_name: &str,
        employee_id: i64,
        role: &str,
        now: f64,
    ) -> Result<BusinessStaff> {
        let role = role.trim().to_ascii_lowercase();
        let base_salary = match role.as_str() {
            "ceo" => 500_000,
            "cfo" | "cto" => 375_000,
            "coo" | "nhanvien" => 250_000,
            _ => return Err(anyhow!("unknown staff role '{role}'")),
        };
        if !now.is_finite() || now < 0.0 {
            return Err(anyhow!("staff timestamp must be finite and nonnegative"));
        }
        if employee_id == owner_id && role != "ceo" {
            return Err(anyhow!("owner may only hire themself as CEO"));
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let company = company_in_tx(&mut tx, company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        require_owner(&company, owner_id, "hire staff")?;
        let existing: Option<i64> =
            sqlx::query_scalar("SELECT 1 FROM biz_staff WHERE company_id=? AND user_id=?")
                .bind(company.id)
                .bind(employee_id)
                .fetch_optional(&mut *tx)
                .await?;
        if existing.is_some() {
            return Err(anyhow!("employee is already on the company roster"));
        }
        let capital =
            (i128::from(company.total_shares) * i128::from(company.price_per_share)).max(1);
        let mut salary = (capital / 200_000 * 100).max(500);
        salary = match role.as_str() {
            "ceo" => salary * 2,
            "cfo" | "cto" => salary * 3 / 2,
            _ => salary,
        }
        .max(i128::from(base_salary));
        let salary = i64::try_from(salary).map_err(|_| anyhow!("staff salary overflow"))?;
        let signing_bonus = salary / 4;
        sqlx::query(
            "INSERT INTO biz_staff(company_id,user_id,role,salary,joined_at)
             VALUES(?,?,?,?,?)",
        )
        .bind(company.id)
        .bind(employee_id)
        .bind(&role)
        .bind(salary)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        if signing_bonus > 0 {
            let debit = sqlx::query("UPDATE companies SET cash=cash-? WHERE id=? AND cash>=?")
                .bind(signing_bonus)
                .bind(company.id)
                .bind(signing_bonus)
                .execute(&mut *tx)
                .await?;
            if debit.rows_affected() != 1 {
                return Err(anyhow!(
                    "company cash is insufficient for the signing bonus"
                ));
            }
            credit_user_with_kind(
                &mut tx,
                employee_id,
                signing_bonus,
                now,
                &format!("signing {role} {}", company.name),
                "company",
            )
            .await?;
        }
        tx.commit().await?;
        Ok(BusinessStaff {
            user_id: employee_id,
            role,
            salary,
        })
    }

    pub async fn fire(
        &self,
        owner_id: i64,
        company_name: &str,
        employee_id: i64,
    ) -> Result<String> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let company = company_in_tx(&mut tx, company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        require_owner(&company, owner_id, "remove staff")?;
        let removed = sqlx::query("DELETE FROM biz_staff WHERE company_id=? AND user_id=?")
            .bind(company.id)
            .bind(employee_id)
            .execute(&mut *tx)
            .await?;
        if removed.rows_affected() == 0 {
            return Err(anyhow!("employee is not on the company roster"));
        }
        tx.commit().await?;
        Ok(company.name)
    }

    pub async fn staff(&self, company_name: &str) -> Result<Vec<BusinessStaff>> {
        let company = self
            .company(company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        sqlx::query_as(
            "SELECT user_id,role,salary FROM biz_staff
             WHERE company_id=? ORDER BY salary DESC",
        )
        .bind(company.id)
        .fetch_all(&self.pool)
        .await
        .map_err(Into::into)
    }

    pub async fn shares_held(&self, user_id: i64, company_name: &str) -> Result<i64> {
        let company = self
            .company(company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        sqlx::query_scalar(
            "SELECT COALESCE((SELECT amount FROM shares WHERE user_id=? AND company_id=?),0)",
        )
        .bind(user_id)
        .bind(company.id)
        .fetch_one(&self.pool)
        .await
        .map_err(Into::into)
    }

    pub async fn top_shareholders(
        &self,
        company_name: &str,
        limit: i64,
    ) -> Result<Vec<(i64, i64)>> {
        let company = self
            .company(company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        sqlx::query_as(
            "SELECT user_id,amount FROM shares
             WHERE company_id=? AND amount>0
             ORDER BY amount DESC,user_id ASC LIMIT ?",
        )
        .bind(company.id)
        .bind(limit.clamp(1, 25))
        .fetch_all(&self.pool)
        .await
        .map_err(Into::into)
    }

    pub async fn invest_company(
        &self,
        investor_id: i64,
        company_name: &str,
        requested_amount: i64,
        now: f64,
    ) -> Result<CompanyInvestment> {
        if requested_amount <= 0 {
            return Err(anyhow!("investment amount must be positive"));
        }
        if !now.is_finite() || now < 0.0 {
            return Err(anyhow!(
                "investment timestamp must be finite and nonnegative"
            ));
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let company = company_in_tx(&mut tx, company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        if company.price_per_share <= 0 || company.total_shares <= 0 {
            return Err(anyhow!("company share data is invalid"));
        }
        let shares = requested_amount / company.price_per_share;
        if shares < 1 {
            return Err(anyhow!("investment is insufficient to buy one share"));
        }
        let cost = shares
            .checked_mul(company.price_per_share)
            .ok_or_else(|| anyhow!("investment amount overflow"))?;
        let new_cash = company
            .cash
            .checked_add(cost)
            .ok_or_else(|| anyhow!("company cash balance overflow"))?;
        let new_total = company
            .total_shares
            .checked_add(shares)
            .ok_or_else(|| anyhow!("company share count overflow"))?;

        debit_user(
            &mut tx,
            investor_id,
            cost,
            now,
            &format!("company investment {}", company.name),
        )
        .await?;
        let cash_update = sqlx::query(
            "UPDATE companies SET cash=?,total_shares=?
             WHERE id=? AND cash=? AND total_shares=?",
        )
        .bind(new_cash)
        .bind(new_total)
        .bind(company.id)
        .bind(company.cash)
        .bind(company.total_shares)
        .execute(&mut *tx)
        .await?;
        if cash_update.rows_affected() != 1 {
            return Err(anyhow!("company changed during investment"));
        }

        let existing_shares: Option<i64> =
            sqlx::query_scalar("SELECT amount FROM shares WHERE user_id=? AND company_id=?")
                .bind(investor_id)
                .bind(company.id)
                .fetch_optional(&mut *tx)
                .await?;
        let investor_shares = existing_shares
            .unwrap_or(0)
            .checked_add(shares)
            .ok_or_else(|| anyhow!("share balance overflow"))?;
        if existing_shares.is_some() {
            sqlx::query("UPDATE shares SET amount=? WHERE user_id=? AND company_id=?")
                .bind(investor_shares)
                .bind(investor_id)
                .bind(company.id)
                .execute(&mut *tx)
                .await?;
        } else {
            sqlx::query("INSERT INTO shares(user_id,company_id,amount) VALUES(?,?,?)")
                .bind(investor_id)
                .bind(company.id)
                .bind(investor_shares)
                .execute(&mut *tx)
                .await?;
        }

        let leader: Option<(i64, i64)> = sqlx::query_as(
            "SELECT user_id,amount FROM shares WHERE company_id=?
             ORDER BY amount DESC,user_id ASC LIMIT 1",
        )
        .bind(company.id)
        .fetch_optional(&mut *tx)
        .await?;
        let new_owner = leader.and_then(|(user_id, amount)| {
            (user_id != company.owner_id && i128::from(amount) * 2 > i128::from(new_total))
                .then_some(user_id)
        });
        if let Some(owner_id) = new_owner {
            sqlx::query("UPDATE companies SET owner_id=? WHERE id=?")
                .bind(owner_id)
                .bind(company.id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(CompanyInvestment {
            company: company.name,
            shares,
            cost,
            new_owner,
        })
    }

    pub async fn pay_company_dividend(
        &self,
        owner_id: i64,
        company_name: &str,
        now: f64,
    ) -> Result<CompanyDividend> {
        if !now.is_finite() || now < 0.0 {
            return Err(anyhow!("dividend timestamp must be finite and nonnegative"));
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let company = company_in_tx(&mut tx, company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        require_owner(&company, owner_id, "pay dividends")?;
        if company.cash < 5_000_000 {
            return Err(anyhow!(
                "company needs at least 5,000,000 cash to pay dividends"
            ));
        }
        if company.total_shares <= 0 {
            return Err(anyhow!("company share count is invalid"));
        }
        let holders: Vec<(i64, i64)> =
            sqlx::query_as("SELECT user_id,amount FROM shares WHERE company_id=? AND amount>0")
                .bind(company.id)
                .fetch_all(&mut *tx)
                .await?;
        if holders.is_empty() {
            return Err(anyhow!("company has no shareholders"));
        }
        let per_share = company.cash / company.total_shares;
        let mut distributed = 0_i128;
        for (user_id, shares) in &holders {
            let payout = i128::from(*shares)
                .checked_mul(i128::from(per_share))
                .ok_or_else(|| anyhow!("dividend payout overflow"))?;
            distributed = distributed
                .checked_add(payout)
                .ok_or_else(|| anyhow!("total dividend overflow"))?;
            let payout = i64::try_from(payout).map_err(|_| anyhow!("dividend payout overflow"))?;
            credit_user_with_kind(
                &mut tx,
                *user_id,
                payout,
                now,
                &format!("dividend {}", company.name),
                "company",
            )
            .await?;
        }
        let distributed =
            i64::try_from(distributed).map_err(|_| anyhow!("total dividend overflow"))?;
        if distributed > company.cash {
            return Err(anyhow!("dividend exceeds company cash"));
        }
        let cash_update = sqlx::query("UPDATE companies SET cash=cash-? WHERE id=? AND cash>=?")
            .bind(distributed)
            .bind(company.id)
            .bind(distributed)
            .execute(&mut *tx)
            .await?;
        if cash_update.rows_affected() != 1 {
            return Err(anyhow!("company cash changed during dividend payment"));
        }
        tx.commit().await?;
        Ok(CompanyDividend {
            company: company.name,
            holder_count: holders.len(),
            distributed,
        })
    }

    pub async fn sell_company(
        &self,
        owner_id: i64,
        buyer_id: i64,
        company_name: &str,
        price: i64,
        now: f64,
    ) -> Result<CompanySale> {
        if price <= 0 {
            return Err(anyhow!("company sale price must be positive"));
        }
        if !now.is_finite() || now < 0.0 {
            return Err(anyhow!(
                "company sale timestamp must be finite and nonnegative"
            ));
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let company = company_in_tx(&mut tx, company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        require_owner(&company, owner_id, "sell the company")?;
        debit_user(
            &mut tx,
            buyer_id,
            price,
            now,
            &format!("company purchase {}", company.name),
        )
        .await?;
        credit_user(
            &mut tx,
            owner_id,
            price,
            now,
            &format!("company sale {}", company.name),
        )
        .await?;
        let owner_update = sqlx::query("UPDATE companies SET owner_id=? WHERE id=?")
            .bind(buyer_id)
            .bind(company.id)
            .execute(&mut *tx)
            .await?;
        if owner_update.rows_affected() != 1 {
            return Err(anyhow!("company ownership changed during sale"));
        }

        if buyer_id != owner_id {
            let founder_shares: Option<i64> =
                sqlx::query_scalar("SELECT amount FROM shares WHERE user_id=? AND company_id=?")
                    .bind(owner_id)
                    .bind(company.id)
                    .fetch_optional(&mut *tx)
                    .await?;
            if let Some(founder_shares) = founder_shares.filter(|amount| *amount > 0) {
                let buyer_shares: Option<i64> = sqlx::query_scalar(
                    "SELECT amount FROM shares WHERE user_id=? AND company_id=?",
                )
                .bind(buyer_id)
                .bind(company.id)
                .fetch_optional(&mut *tx)
                .await?;
                let transferred = buyer_shares
                    .unwrap_or(0)
                    .checked_add(founder_shares)
                    .ok_or_else(|| anyhow!("buyer share balance overflow"))?;
                let deleted = sqlx::query("DELETE FROM shares WHERE user_id=? AND company_id=?")
                    .bind(owner_id)
                    .bind(company.id)
                    .execute(&mut *tx)
                    .await?;
                if deleted.rows_affected() != 1 {
                    return Err(anyhow!("founder shares changed during company sale"));
                }
                if buyer_shares.is_some() {
                    sqlx::query("UPDATE shares SET amount=? WHERE user_id=? AND company_id=?")
                        .bind(transferred)
                        .bind(buyer_id)
                        .bind(company.id)
                        .execute(&mut *tx)
                        .await?;
                } else {
                    sqlx::query("INSERT INTO shares(user_id,company_id,amount) VALUES(?,?,?)")
                        .bind(buyer_id)
                        .bind(company.id)
                        .bind(transferred)
                        .execute(&mut *tx)
                        .await?;
                }
            }
        }
        tx.commit().await?;
        Ok(CompanySale {
            company: company.name,
            buyer_id,
            price,
        })
    }

    pub async fn sell_shares_to_npc(
        &self,
        user_id: i64,
        company_name: &str,
        requested_shares: i64,
        now: f64,
    ) -> Result<NpcSale> {
        if requested_shares <= 0 {
            return Err(anyhow!("share count must be positive"));
        }
        if !now.is_finite() || now < 0.0 {
            return Err(anyhow!("sale timestamp must be finite and nonnegative"));
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let company = company_in_tx(&mut tx, company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        let held: i64 = sqlx::query_scalar(
            "SELECT COALESCE((SELECT amount FROM shares WHERE user_id=? AND company_id=?),0)",
        )
        .bind(user_id)
        .bind(company.id)
        .fetch_one(&mut *tx)
        .await?;
        let owned_shares = requested_shares.min(held);
        if owned_shares <= 0 {
            return Err(anyhow!("seller owns no shares in this company"));
        }
        let npc_price = (i128::from(company.price_per_share)
            * i128::from(100 - NPC_BUYBACK_DISCOUNT_PCT)
            / 100)
            .max(1);
        let npc_price = i64::try_from(npc_price).map_err(|_| anyhow!("NPC price overflow"))?;
        let affordable = company.cash.max(0) / npc_price;
        let shares = owned_shares.min(affordable);
        if shares <= 0 {
            return Err(anyhow!("company has insufficient cash for the NPC buyback"));
        }
        let gross = npc_price
            .checked_mul(shares)
            .ok_or_else(|| anyhow!("NPC purchase amount overflow"))?;
        let tax = (i128::from(gross) * i128::from(SHARE_TRADE_TAX_PCT) / 100) as i64;
        let payout = gross - tax;

        let debit = sqlx::query("UPDATE companies SET cash=cash-? WHERE id=? AND cash>=?")
            .bind(gross)
            .bind(company.id)
            .bind(gross)
            .execute(&mut *tx)
            .await?;
        if debit.rows_affected() != 1 {
            return Err(anyhow!("company has insufficient cash for the NPC buyback"));
        }
        credit_user_with_kind(
            &mut tx,
            user_id,
            payout,
            now,
            &format!("NPC share sale {}", company.name),
            "company",
        )
        .await?;
        let share_update = sqlx::query(
            "UPDATE shares SET amount=amount-?
             WHERE user_id=? AND company_id=? AND amount>=?",
        )
        .bind(shares)
        .bind(user_id)
        .bind(company.id)
        .bind(shares)
        .execute(&mut *tx)
        .await?;
        if share_update.rows_affected() != 1 {
            return Err(anyhow!("share balance changed during NPC sale"));
        }
        tx.commit().await?;
        Ok(NpcSale {
            company: company.name,
            shares,
            price_per_share: npc_price,
            gross,
            tax,
            payout,
        })
    }

    pub async fn board(&self, company_name: &str) -> Result<CompanyBoard> {
        let company = self
            .company(company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        let chair_id: Option<i64> =
            sqlx::query_scalar("SELECT chair_id FROM biz_board WHERE company_id=?")
                .bind(company.id)
                .fetch_optional(&self.pool)
                .await?;
        let holders = sqlx::query_as(
            "SELECT user_id,amount FROM shares
             WHERE company_id=? AND amount>0 ORDER BY amount DESC,user_id ASC LIMIT 10",
        )
        .bind(company.id)
        .fetch_all(&self.pool)
        .await?;
        Ok(CompanyBoard {
            company: company.name,
            owner_id: company.owner_id,
            chair_id,
            holders,
        })
    }

    pub async fn elect_chair(
        &self,
        voter_id: i64,
        company_name: &str,
        candidate_id: i64,
        now: f64,
    ) -> Result<CompanyElection> {
        if !now.is_finite() || now < 0.0 {
            return Err(anyhow!("election timestamp must be finite and nonnegative"));
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let company = company_in_tx(&mut tx, company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        let voter_shares: i64 = sqlx::query_scalar(
            "SELECT COALESCE((SELECT amount FROM shares WHERE user_id=? AND company_id=?),0)",
        )
        .bind(voter_id)
        .bind(company.id)
        .fetch_one(&mut *tx)
        .await?;
        if voter_shares <= 0 {
            return Err(anyhow!("voter must own company shares"));
        }
        if voter_id == candidate_id {
            return Err(anyhow!("shareholders cannot vote for themselves"));
        }
        let candidate_shares: i64 = sqlx::query_scalar(
            "SELECT COALESCE((SELECT amount FROM shares WHERE user_id=? AND company_id=?),0)",
        )
        .bind(candidate_id)
        .bind(company.id)
        .fetch_one(&mut *tx)
        .await?;
        if candidate_shares <= 0 {
            return Err(anyhow!("candidate must own company shares"));
        }
        let today = (now / 86_400.0).floor() as i64;
        sqlx::query(
            "INSERT INTO biz_votes(company_id,voter_id,candidate,voted_on) VALUES(?,?,?,?)
             ON CONFLICT(company_id,voter_id) DO UPDATE
             SET candidate=excluded.candidate,voted_on=excluded.voted_on",
        )
        .bind(company.id)
        .bind(voter_id)
        .bind(candidate_id)
        .bind(today)
        .execute(&mut *tx)
        .await?;
        let tally: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT candidate,COUNT(*) FROM biz_votes
             WHERE company_id=? AND voted_on=?
             GROUP BY candidate ORDER BY COUNT(*) DESC,candidate ASC",
        )
        .bind(company.id)
        .bind(today)
        .fetch_all(&mut *tx)
        .await?;
        let leader = tally.first().copied();
        if let Some((chair_id, _)) = leader {
            sqlx::query(
                "INSERT INTO biz_board(company_id,chair_id,elected_at) VALUES(?,?,?)
                 ON CONFLICT(company_id) DO UPDATE
                 SET chair_id=excluded.chair_id,elected_at=excluded.elected_at",
            )
            .bind(company.id)
            .bind(chair_id)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(CompanyElection {
            company: company.name,
            leader,
            tally,
        })
    }

    pub async fn overview(&self, company_name: &str) -> Result<CompanyOverview> {
        let company = self
            .company(company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        let meta: Option<(String, i64, i64, i64)> = sqlx::query_as(
            "SELECT industry,reputation,tax_paid,total_earned FROM biz_meta WHERE company_id=?",
        )
        .bind(company.id)
        .fetch_optional(&self.pool)
        .await?;
        let staff_count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM biz_staff WHERE company_id=? AND active=1")
                .bind(company.id)
                .fetch_one(&self.pool)
                .await?;
        let (industry, reputation, tax_paid, total_earned) =
            meta.unwrap_or_else(|| ("dichvu".to_string(), 0, 0, 0));
        Ok(CompanyOverview {
            company: company.name,
            owner_id: company.owner_id,
            total_shares: company.total_shares,
            price_per_share: company.price_per_share,
            cash: company.cash,
            industry,
            reputation,
            tax_paid,
            total_earned,
            staff_count,
        })
    }

    pub async fn buy_contract(
        &self,
        owner_id: i64,
        company_name: &str,
        kind: &str,
        now: f64,
    ) -> Result<BusinessContract> {
        let kind = kind.trim().to_ascii_lowercase();
        let (cost, days) =
            contract_terms(&kind).ok_or_else(|| anyhow!("unknown contract type '{kind}'"))?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let company = company_in_tx(&mut tx, company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        require_owner(&company, owner_id, "purchase a contract")?;
        let updated = sqlx::query("UPDATE companies SET cash=cash-? WHERE id=? AND cash>=?")
            .bind(cost)
            .bind(company.id)
            .bind(cost)
            .execute(&mut *tx)
            .await?;
        if updated.rows_affected() != 1 {
            return Err(anyhow!("company has insufficient cash"));
        }
        let until = now + days as f64 * 86_400.0;
        sqlx::query(
            "INSERT INTO biz_contract(company_id,kind,until,cost) VALUES(?,?,?,?)
             ON CONFLICT(company_id) DO UPDATE SET
               kind=excluded.kind, until=excluded.until, cost=excluded.cost",
        )
        .bind(company.id)
        .bind(&kind)
        .bind(until)
        .bind(cost)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(BusinessContract { kind, until, cost })
    }

    pub async fn contract(&self, company_name: &str) -> Result<Option<BusinessContract>> {
        let Some(company) = self.company(company_name).await? else {
            return Err(anyhow!("company does not exist"));
        };
        sqlx::query_as::<_, BusinessContract>(
            "SELECT kind, until, cost FROM biz_contract WHERE company_id=?",
        )
        .bind(company.id)
        .fetch_optional(&self.pool)
        .await
        .map_err(Into::into)
    }

    pub async fn list_contracts(&self) -> Result<Vec<(String, String, i64, f64, i64)>> {
        sqlx::query_as(
            "SELECT c.name, bc.kind, bc.cost, bc.until, c.id
             FROM biz_contract bc JOIN companies c ON c.id=bc.company_id
             ORDER BY c.name COLLATE NOCASE",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(Into::into)
    }

    pub async fn ipo(&self, owner_id: i64, company_name: &str, now: f64) -> Result<i64> {
        let mut tx = self.pool.begin().await?;
        let company = company_in_tx(&mut tx, company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        require_owner(&company, owner_id, "list the company")?;
        let capital = i128::from(company.total_shares) * i128::from(company.price_per_share);
        if capital < i128::from(IPO_MIN_CAPITAL) {
            return Err(anyhow!("company capital is below the listing minimum"));
        }
        let listed: i64 =
            sqlx::query_scalar("SELECT COALESCE(listed,0) FROM biz_meta WHERE company_id=?")
                .bind(company.id)
                .fetch_optional(&mut *tx)
                .await?
                .unwrap_or(0);
        if listed != 0 {
            return Err(anyhow!("company is already listed"));
        }
        let new_price = i64::try_from(
            i128::from(company.price_per_share) * i128::from(IPO_BONUS_NUMERATOR) / 100,
        )
        .map_err(|_| anyhow!("listed share price exceeds supported range"))?
        .max(1);
        sqlx::query(
            "INSERT INTO biz_meta(company_id, industry, created_at, listed)
             VALUES(?, 'dichvu', ?, 1)
             ON CONFLICT(company_id) DO UPDATE SET listed=1",
        )
        .bind(company.id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE companies SET price_per_share=? WHERE id=?")
            .bind(new_price)
            .bind(company.id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO biz_listing(company_id,listed_at,price,change_pct)
             VALUES(?,?,?,0)
             ON CONFLICT(company_id) DO UPDATE SET
               price=excluded.price",
        )
        .bind(company.id)
        .bind(now)
        .bind(new_price)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(new_price)
    }

    pub async fn reprice_listed(
        &self,
        company_id: i64,
        profit: i64,
        capital: i64,
    ) -> Result<Option<(i64, i64)>> {
        let mut tx = self.pool.begin().await?;
        let result = reprice_listed_in_tx(&mut tx, company_id, profit, capital).await?;
        tx.commit().await?;
        Ok(result)
    }

    pub async fn run_business_day(
        &self,
        requester_id: i64,
        company_name: &str,
        now: f64,
    ) -> Result<Option<BusinessDayReport>> {
        if !now.is_finite() || now < 0.0 {
            return Err(anyhow!("business timestamp must be finite and nonnegative"));
        }
        let today = (now / 86_400.0).floor() as i64;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let company = company_in_tx(&mut tx, company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;

        let staff_access: Option<i64> = if requester_id == company.owner_id {
            Some(1)
        } else {
            sqlx::query_scalar(
                "SELECT 1 FROM biz_staff
                 WHERE company_id=? AND user_id=? AND role='ceo' AND active=1",
            )
            .bind(company.id)
            .bind(requester_id)
            .fetch_optional(&mut *tx)
            .await?
        };
        if staff_access.is_none() {
            return Err(anyhow!(
                "only the company chair or active CEO may run business"
            ));
        }

        sqlx::query(
            "INSERT OR IGNORE INTO biz_meta(company_id,industry,created_at)
             VALUES(?,'dichvu',?)",
        )
        .bind(company.id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        let (industry_key, last_tick, reputation, tax_paid, total_earned): (
            String,
            f64,
            i64,
            i64,
            i64,
        ) = sqlx::query_as(
            "SELECT COALESCE(industry,'dichvu'),COALESCE(last_tick,0),
                    COALESCE(reputation,0),COALESCE(tax_paid,0),
                    COALESCE(total_earned,0)
             FROM biz_meta WHERE company_id=?",
        )
        .bind(company.id)
        .fetch_one(&mut *tx)
        .await?;
        if last_tick.is_finite() && (last_tick / 86_400.0).floor() as i64 == today {
            tx.rollback().await?;
            return Ok(None);
        }

        let capital_value = i128::from(company.total_shares) * i128::from(company.price_per_share);
        if capital_value < i128::from(MIN_BUSINESS_CAPITAL) {
            return Err(anyhow!("company capital is below the business minimum"));
        }
        let capital = i64::try_from(capital_value)
            .map_err(|_| anyhow!("company capital exceeds the supported range"))?;
        let (industry, rate, cost_rate, risk) = industry_terms(&industry_key);

        let contract: Option<(String, f64)> =
            sqlx::query_as("SELECT kind,until FROM biz_contract WHERE company_id=?")
                .bind(company.id)
                .fetch_optional(&mut *tx)
                .await?;
        let boost = contract
            .filter(|(_, until)| *until > now)
            .map(|(kind, _)| contract_boost(&kind))
            .unwrap_or(1.0);
        let shock = business_daily_shock(company.id, today, &industry_key, risk);
        let revenue_multiplier_bps = ((rate * shock * boost) * 10_000.0).floor() as i128;
        let revenue = checked_amount_i128(
            i128::from(capital).saturating_mul(revenue_multiplier_bps) / 10_000,
            "revenue",
        )?;
        let operating_cost_bps = (cost_rate * 10_000.0).floor() as i128;
        let operating_cost = checked_amount_i128(
            i128::from(revenue).saturating_mul(operating_cost_bps) / 10_000,
            "operating cost",
        )?;
        let operating_profit = revenue
            .checked_sub(operating_cost)
            .ok_or_else(|| anyhow!("operating profit overflow"))?;

        let staff = sqlx::query_as::<_, (i64, i64)>(
            "SELECT user_id,salary FROM biz_staff WHERE company_id=? AND active=1",
        )
        .bind(company.id)
        .fetch_all(&mut *tx)
        .await?;
        let mut payroll = 0_i64;
        for (_, salary) in &staff {
            if *salary < 0 {
                return Err(anyhow!("active staff salary cannot be negative"));
            }
            payroll = payroll
                .checked_add(*salary)
                .ok_or_else(|| anyhow!("payroll total overflow"))?;
        }
        if i128::from(payroll) > i128::from(operating_profit) + i128::from(company.cash) {
            return Err(anyhow!("company cannot afford the current payroll"));
        }
        let profit_before_tax = operating_profit
            .checked_sub(payroll)
            .ok_or_else(|| anyhow!("profit after payroll overflow"))?;
        let tax = if profit_before_tax > 0 {
            i64::try_from(
                i128::from(profit_before_tax) * i128::from(CORPORATE_TAX_NUMERATOR)
                    / i128::from(RATE_DENOMINATOR),
            )
            .map_err(|_| anyhow!("corporate tax overflow"))?
        } else {
            0
        };
        let profit = profit_before_tax
            .checked_sub(tax)
            .ok_or_else(|| anyhow!("net profit overflow"))?;
        let total_cost = operating_cost
            .checked_add(payroll)
            .ok_or_else(|| anyhow!("total business costs overflow"))?;
        let cash_value = i128::from(company.cash) + i128::from(revenue)
            - i128::from(operating_cost)
            - i128::from(payroll)
            - i128::from(tax);
        if !(0..=i128::from(i64::MAX)).contains(&cash_value) {
            return Err(anyhow!(
                "resulting company cash is outside the supported range"
            ));
        }
        let mut new_cash = cash_value as i64;
        let new_tax_paid = tax_paid
            .checked_add(tax)
            .ok_or_else(|| anyhow!("cumulative tax total overflow"))?;
        let new_total_earned = total_earned
            .checked_add(profit.max(0))
            .ok_or_else(|| anyhow!("cumulative earnings total overflow"))?;
        let new_reputation = reputation
            .saturating_add(if profit > 0 { 1 } else { -1 })
            .max(0);

        for (user_id, salary) in &staff {
            credit_user_with_kind(
                &mut tx,
                *user_id,
                *salary,
                now,
                &format!("salary {}", company.name),
                "company",
            )
            .await?;
        }
        sqlx::query("UPDATE companies SET cash=? WHERE id=?")
            .bind(new_cash)
            .bind(company.id)
            .execute(&mut *tx)
            .await?;
        let debt_interest = apply_debt_interest_in_tx(&mut tx, company.id, today, new_cash)
            .await?
            .unwrap_or(DebtInterestResult {
                interest: 0,
                paid: 0,
                cash: new_cash,
            });
        new_cash = debt_interest.cash;
        let remaining_debt: i64 = sqlx::query_scalar(
            "SELECT COALESCE((SELECT amount FROM biz_debt WHERE company_id=?),0)",
        )
        .bind(company.id)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE biz_meta SET last_tick=?,tax_paid=?,total_earned=?,reputation=?
             WHERE company_id=?",
        )
        .bind(now)
        .bind(new_tax_paid)
        .bind(new_total_earned)
        .bind(new_reputation)
        .bind(company.id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO biz_history(company_id,day,revenue,cost,profit,tax)
             VALUES(?,?,?,?,?,?)",
        )
        .bind(company.id)
        .bind(today)
        .bind(revenue)
        .bind(total_cost)
        .bind(profit)
        .bind(tax)
        .execute(&mut *tx)
        .await?;
        let price_change = reprice_listed_in_tx(&mut tx, company.id, profit, capital).await?;
        tx.commit().await?;
        Ok(Some(BusinessDayReport {
            company: company.name,
            industry: industry.to_string(),
            capital,
            revenue,
            operating_cost,
            payroll,
            tax,
            profit,
            cash: new_cash,
            debt_interest: debt_interest.interest,
            debt_payment: debt_interest.paid,
            remaining_debt,
            price_change,
        }))
    }

    pub async fn bankruptcy_status(&self, company_name: &str) -> Result<BankruptcyStatus> {
        let company = self
            .company(company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        let last_tick: Option<f64> =
            sqlx::query_scalar("SELECT last_tick FROM biz_meta WHERE company_id=?")
                .bind(company.id)
                .fetch_optional(&self.pool)
                .await?;
        let mut streak = 0;
        if last_tick.unwrap_or(0.0) != 0.0 {
            let history = sqlx::query_as::<_, (i64, i64)>(
                "SELECT day, SUM(profit) FROM biz_history WHERE company_id=?
                 GROUP BY day ORDER BY day DESC LIMIT ?",
            )
            .bind(company.id)
            .bind(BANKRUPT_DAYS)
            .fetch_all(&self.pool)
            .await?;
            let mut expected_day = None;
            for (day, profit) in history {
                if profit > 0 || expected_day.is_some_and(|expected| day != expected) {
                    break;
                }
                streak += 1;
                expected_day = Some(day - 1);
                if streak >= BANKRUPT_DAYS {
                    break;
                }
            }
        }
        let holders: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM shares WHERE company_id=? AND amount>0")
                .bind(company.id)
                .fetch_one(&self.pool)
                .await?;
        Ok(BankruptcyStatus {
            company: company.name,
            loss_streak: streak,
            holders,
            bankrupt: streak >= BANKRUPT_DAYS,
        })
    }

    pub async fn bankrupt(&self, company_name: &str) -> Result<i64> {
        let mut tx = self.pool.begin().await?;
        let company = company_in_tx(&mut tx, company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        let last_tick: Option<f64> =
            sqlx::query_scalar("SELECT last_tick FROM biz_meta WHERE company_id=?")
                .bind(company.id)
                .fetch_optional(&mut *tx)
                .await?;
        if last_tick.unwrap_or(0.0) == 0.0 {
            return Err(anyhow!("company has not run business yet"));
        }
        let history = sqlx::query_as::<_, (i64, i64)>(
            "SELECT day,SUM(profit) FROM biz_history WHERE company_id=?
             GROUP BY day ORDER BY day DESC LIMIT ?",
        )
        .bind(company.id)
        .bind(BANKRUPT_DAYS)
        .fetch_all(&mut *tx)
        .await?;
        let mut streak = 0;
        let mut expected_day = None;
        for (day, profit) in history {
            if profit > 0 || expected_day.is_some_and(|expected| day != expected) {
                break;
            }
            streak += 1;
            expected_day = Some(day - 1);
        }
        if streak < BANKRUPT_DAYS {
            return Err(anyhow!("company has not had three consecutive loss days"));
        }
        let holders = sqlx::query_as::<_, (i64, i64)>(
            "SELECT user_id, amount FROM shares WHERE company_id=?",
        )
        .bind(company.id)
        .fetch_all(&mut *tx)
        .await?;
        let mut removed = 0_i64;
        for (user_id, amount) in holders {
            if amount <= 0 {
                continue;
            }
            let result = sqlx::query(
                "UPDATE shares SET amount=amount-?
                 WHERE user_id=? AND company_id=? AND amount>=?",
            )
            .bind(amount)
            .bind(user_id)
            .bind(company.id)
            .bind(amount)
            .execute(&mut *tx)
            .await?;
            if result.rows_affected() == 1 {
                removed = removed
                    .checked_add(amount)
                    .ok_or_else(|| anyhow!("removed share count overflow"))?;
            }
        }
        sqlx::query("DELETE FROM shares WHERE company_id=?")
            .bind(company.id)
            .execute(&mut *tx)
            .await?;
        for table in [
            "biz_meta",
            "biz_staff",
            "biz_board",
            "biz_votes",
            "biz_preferred",
            "biz_esop",
            "biz_contract",
            "biz_debt",
            "biz_debt_log",
            "biz_listing",
            "biz_history",
            "biz_takeover",
        ] {
            let sql = format!("DELETE FROM {table} WHERE company_id=?");
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(company.id)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("DELETE FROM companies WHERE id=?")
            .bind(company.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(removed)
    }

    pub async fn buy_preferred(
        &self,
        user_id: i64,
        company_name: &str,
        shares: i64,
        now: f64,
    ) -> Result<i64> {
        if shares <= 0 {
            return Err(anyhow!("share count must be positive"));
        }
        let mut tx = self.pool.begin().await?;
        let company = company_in_tx(&mut tx, company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        let preferred_price = company
            .price_per_share
            .checked_mul(2)
            .ok_or_else(|| anyhow!("preferred share price overflow"))?
            .max(1);
        let cost = preferred_price
            .checked_mul(shares)
            .ok_or_else(|| anyhow!("purchase amount overflow"))?;
        let debit = AtomicBalanceRepository::apply_delta(
            &mut tx,
            user_id,
            -cost,
            "preferred_share",
            "preferred share purchase",
            Some(&format!("preferred-{user_id}-{company_name}-{shares}")),
        )
        .await;
        if debit.is_err() {
            return Err(anyhow!("wallet has insufficient funds"));
        }
        let credit = sqlx::query("UPDATE companies SET cash=cash+? WHERE id=? AND cash<=?")
            .bind(cost)
            .bind(company.id)
            .bind(i64::MAX - cost)
            .execute(&mut *tx)
            .await?;
        if credit.rows_affected() != 1 {
            return Err(anyhow!("company cash balance overflow"));
        }
        let preferred_update = sqlx::query(
            "INSERT INTO biz_preferred(company_id,user_id,shares) VALUES(?,?,?)
             ON CONFLICT(company_id,user_id) DO UPDATE SET shares=shares+excluded.shares
             WHERE shares<=?",
        )
        .bind(company.id)
        .bind(user_id)
        .bind(shares)
        .bind(i64::MAX - shares)
        .execute(&mut *tx)
        .await?;
        if preferred_update.rows_affected() != 1 {
            return Err(anyhow!("preferred share count overflow"));
        }
        record_business_transaction(&mut tx, user_id, -cost, now, "preferred share purchase")
            .await?;
        tx.commit().await?;
        Ok(cost)
    }

    pub async fn preferred_holders(&self, company_name: &str) -> Result<Vec<(i64, i64)>> {
        let company = self
            .company(company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        sqlx::query_as(
            "SELECT user_id,shares FROM biz_preferred WHERE company_id=? ORDER BY shares DESC",
        )
        .bind(company.id)
        .fetch_all(&self.pool)
        .await
        .map_err(Into::into)
    }

    pub async fn grant_esop(
        &self,
        owner_id: i64,
        company_name: &str,
        employee_id: i64,
        shares: i64,
    ) -> Result<i64> {
        if shares <= 0 {
            return Err(anyhow!("share count must be positive"));
        }
        let mut tx = self.pool.begin().await?;
        let company = company_in_tx(&mut tx, company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        require_owner(&company, owner_id, "grant ESOP shares")?;
        let is_staff: Option<i64> = sqlx::query_scalar(
            "SELECT 1 FROM biz_staff WHERE company_id=? AND user_id=? AND active=1",
        )
        .bind(company.id)
        .bind(employee_id)
        .fetch_optional(&mut *tx)
        .await?;
        if is_staff.is_none() {
            return Err(anyhow!("recipient is not an active employee"));
        }
        let granted: i64 =
            sqlx::query_scalar("SELECT COALESCE(SUM(shares),0) FROM biz_esop WHERE company_id=?")
                .bind(company.id)
                .fetch_one(&mut *tx)
                .await?;
        let cap = ((company.total_shares as f64) * ESOP_MAX_PCT) as i64;
        if granted.checked_add(shares).is_none_or(|total| total > cap) {
            return Err(anyhow!("ESOP share limit exceeded"));
        }
        let new_total = company
            .total_shares
            .checked_add(shares)
            .ok_or_else(|| anyhow!("total shares overflow"))?;
        sqlx::query("UPDATE companies SET total_shares=? WHERE id=?")
            .bind(new_total)
            .bind(company.id)
            .execute(&mut *tx)
            .await?;
        let share_update = sqlx::query(
            "INSERT INTO shares(user_id,company_id,amount) VALUES(?,?,?)
             ON CONFLICT(user_id,company_id) DO UPDATE SET amount=amount+excluded.amount
             WHERE amount<=?",
        )
        .bind(employee_id)
        .bind(company.id)
        .bind(shares)
        .bind(i64::MAX - shares)
        .execute(&mut *tx)
        .await?;
        if share_update.rows_affected() != 1 {
            return Err(anyhow!("employee share balance overflow"));
        }
        let esop_update = sqlx::query(
            "INSERT INTO biz_esop(company_id,user_id,shares) VALUES(?,?,?)
             ON CONFLICT(company_id,user_id) DO UPDATE SET shares=shares+excluded.shares
             WHERE shares<=?",
        )
        .bind(company.id)
        .bind(employee_id)
        .bind(shares)
        .bind(i64::MAX - shares)
        .execute(&mut *tx)
        .await?;
        if esop_update.rows_affected() != 1 {
            return Err(anyhow!("ESOP share count overflow"));
        }
        tx.commit().await?;
        Ok(new_total)
    }

    pub async fn esop_holders(&self, company_name: &str) -> Result<Vec<(i64, i64)>> {
        let company = self
            .company(company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        sqlx::query_as(
            "SELECT user_id,shares FROM biz_esop WHERE company_id=? ORDER BY shares DESC",
        )
        .bind(company.id)
        .fetch_all(&self.pool)
        .await
        .map_err(Into::into)
    }

    pub async fn takeover(
        &self,
        buyer_owner_id: i64,
        buyer_name: &str,
        target_name: &str,
        shares: i64,
        now: f64,
    ) -> Result<(i64, f64, bool)> {
        if shares <= 0 {
            return Err(anyhow!("share count must be positive"));
        }
        let mut tx = self.pool.begin().await?;
        let buyer = company_in_tx(&mut tx, buyer_name)
            .await?
            .ok_or_else(|| anyhow!("buyer company does not exist"))?;
        let target = company_in_tx(&mut tx, target_name)
            .await?
            .ok_or_else(|| anyhow!("target company does not exist"))?;
        require_owner(&buyer, buyer_owner_id, "execute a takeover")?;
        if buyer.id == target.id {
            return Err(anyhow!("a company cannot take over itself"));
        }
        if target.price_per_share <= 0 {
            return Err(anyhow!("target share price is invalid"));
        }
        let available: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(amount),0) FROM shares
             WHERE company_id=? AND user_id<>? AND amount>0",
        )
        .bind(target.id)
        .bind(buyer_owner_id)
        .fetch_one(&mut *tx)
        .await?;
        if available < shares {
            return Err(anyhow!("insufficient shares held by other shareholders"));
        }
        let cost = target
            .price_per_share
            .checked_mul(shares)
            .ok_or_else(|| anyhow!("takeover price overflow"))?;
        let debit = sqlx::query("UPDATE companies SET cash=cash-? WHERE id=? AND cash>=?")
            .bind(cost)
            .bind(buyer.id)
            .bind(cost)
            .execute(&mut *tx)
            .await?;
        if debit.rows_affected() != 1 {
            return Err(anyhow!("buyer company has insufficient cash"));
        }
        let sellers = sqlx::query_as::<_, (i64, i64)>(
            "SELECT user_id,amount FROM shares
             WHERE company_id=? AND user_id<>? AND amount>0 ORDER BY amount DESC",
        )
        .bind(target.id)
        .bind(buyer_owner_id)
        .fetch_all(&mut *tx)
        .await?;
        let mut remaining = shares;
        for (seller_id, amount) in sellers {
            if remaining == 0 {
                break;
            }
            let take = amount.min(remaining);
            let seller_credit = take
                .checked_mul(target.price_per_share)
                .ok_or_else(|| anyhow!("seller payment overflow"))?;
            let changed = sqlx::query(
                "UPDATE shares SET amount=amount-?
                 WHERE user_id=? AND company_id=? AND amount>=?",
            )
            .bind(take)
            .bind(seller_id)
            .bind(target.id)
            .bind(take)
            .execute(&mut *tx)
            .await?;
            if changed.rows_affected() != 1 {
                return Err(anyhow!("share balance changed during takeover"));
            }
            credit_user(&mut tx, seller_id, seller_credit, now, "business takeover").await?;
            remaining -= take;
        }
        if remaining != 0 {
            return Err(anyhow!("could not transfer requested shares"));
        }
        let share_update = sqlx::query(
            "INSERT INTO shares(user_id,company_id,amount) VALUES(?,?,?)
             ON CONFLICT(user_id,company_id) DO UPDATE SET amount=amount+excluded.amount
             WHERE amount<=?",
        )
        .bind(buyer_owner_id)
        .bind(target.id)
        .bind(shares)
        .bind(i64::MAX - shares)
        .execute(&mut *tx)
        .await?;
        if share_update.rows_affected() != 1 {
            return Err(anyhow!("buyer share balance overflow"));
        }
        let owned: i64 =
            sqlx::query_scalar("SELECT amount FROM shares WHERE company_id=? AND user_id=?")
                .bind(target.id)
                .bind(buyer_owner_id)
                .fetch_one(&mut *tx)
                .await?;
        let ratio = if target.total_shares > 0 {
            owned as f64 / target.total_shares as f64
        } else {
            0.0
        };
        let acquired = ratio >= TAKEOVER_PCT;
        if acquired {
            sqlx::query(
                "INSERT INTO biz_takeover(company_id,by_company,at) VALUES(?,?,?)
                 ON CONFLICT(company_id) DO UPDATE SET
                   by_company=excluded.by_company, at=excluded.at",
            )
            .bind(target.id)
            .bind(buyer.id)
            .bind(now)
            .execute(&mut *tx)
            .await?;
            let top_owner: Option<i64> = sqlx::query_scalar(
                "SELECT user_id FROM shares WHERE company_id=? AND amount>0
                 ORDER BY amount DESC LIMIT 1",
            )
            .bind(target.id)
            .fetch_optional(&mut *tx)
            .await?;
            if let Some(top_owner) = top_owner {
                sqlx::query("UPDATE companies SET owner_id=? WHERE id=?")
                    .bind(top_owner)
                    .bind(target.id)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        tx.commit().await?;
        Ok((cost, ratio, acquired))
    }

    pub async fn place_bid(
        &self,
        bidder_id: i64,
        target_name: &str,
        amount: i64,
        now: f64,
    ) -> Result<i64> {
        if amount <= 0 {
            return Err(anyhow!("bid amount must be positive"));
        }
        let mut tx = self.pool.begin().await?;
        let target = company_in_tx(&mut tx, target_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        let market_cap = target
            .price_per_share
            .checked_mul(target.total_shares)
            .filter(|value| *value > 0)
            .ok_or_else(|| anyhow!("company market capitalization must be positive"))?;
        let minimum =
            i64::try_from(i128::from(market_cap) * i128::from(BID_MIN_PREMIUM_NUMERATOR) / 100)
                .map_err(|_| anyhow!("minimum bid overflow"))?;
        if amount < minimum {
            return Err(anyhow!("bid is below required premium"));
        }
        debit_user(&mut tx, bidder_id, amount, now, "business bid escrow").await?;
        ensure_lend_pool(&mut tx).await?;
        let pool_result =
            sqlx::query("UPDATE biz_lend_pool SET balance=balance+? WHERE id=1 AND balance<=?")
                .bind(amount)
                .bind(i64::MAX - amount)
                .execute(&mut *tx)
                .await?;
        if pool_result.rows_affected() != 1 {
            return Err(anyhow!("escrow balance overflow"));
        }
        let until = now + BID_HOLD_DAYS as f64 * 86_400.0;
        let inserted = sqlx::query(
            "INSERT INTO biz_raid(target_id,bidder_id,bidder_company,bid_price,until)
             VALUES(?,?,0,?,?)",
        )
        .bind(target.id)
        .bind(bidder_id)
        .bind(amount)
        .bind(until)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(inserted.last_insert_rowid())
    }

    pub async fn cancel_latest_bid(&self, bidder_id: i64, now: f64) -> Result<(String, i64)> {
        let mut tx = self.pool.begin().await?;
        let bid = sqlx::query_as::<_, (i64, i64, i64)>(
            "SELECT id,target_id,bid_price FROM biz_raid
             WHERE bidder_id=? AND cancelled=0 ORDER BY id DESC LIMIT 1",
        )
        .bind(bidder_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| anyhow!("no active bid exists"))?;
        let name: Option<String> = sqlx::query_scalar("SELECT name FROM companies WHERE id=?")
            .bind(bid.1)
            .fetch_optional(&mut *tx)
            .await?;
        let escrow =
            sqlx::query("UPDATE biz_lend_pool SET balance=balance-? WHERE id=1 AND balance>=?")
                .bind(bid.2)
                .bind(bid.2)
                .execute(&mut *tx)
                .await?;
        if escrow.rows_affected() != 1 {
            return Err(anyhow!("escrow has insufficient funds for refund"));
        }
        credit_user(&mut tx, bidder_id, bid.2, now, "cancel business bid").await?;
        let updated = sqlx::query("UPDATE biz_raid SET cancelled=1 WHERE id=? AND cancelled=0")
            .bind(bid.0)
            .execute(&mut *tx)
            .await?;
        if updated.rows_affected() != 1 {
            return Err(anyhow!("bid was already cancelled"));
        }
        tx.commit().await?;
        Ok((name.unwrap_or_else(|| format!("#{}", bid.1)), bid.2))
    }

    pub async fn active_bids(&self) -> Result<Vec<(i64, Option<String>, i64, f64)>> {
        sqlx::query_as(
            "SELECT r.target_id,c.name,r.bid_price,r.until FROM biz_raid r
             LEFT JOIN companies c ON c.id=r.target_id
             WHERE r.cancelled=0 ORDER BY r.id DESC LIMIT 15",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(Into::into)
    }

    pub async fn loan_company(
        &self,
        owner_id: i64,
        company_name: &str,
        amount: i64,
        now: f64,
    ) -> Result<()> {
        if amount <= 0 {
            return Err(anyhow!("loan amount must be positive"));
        }
        if !now.is_finite() || now < 0.0 {
            return Err(anyhow!("loan timestamp must be finite and nonnegative"));
        }
        let existing_company = self
            .company(company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        require_owner(&existing_company, owner_id, "borrow funds")?;
        self.apply_debt_interest(existing_company.id, now).await?;

        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let company = company_in_tx(&mut tx, company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        require_owner(&company, owner_id, "borrow funds")?;
        let debt = sqlx::query_as::<_, (i64, i64)>(
            "SELECT amount,days_left FROM biz_debt WHERE company_id=?",
        )
        .bind(company.id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((balance, days_left)) = debt {
            if days_left > 0 {
                return Err(anyhow!("company has an existing active loan"));
            }
            if balance > 0 {
                return Err(anyhow!("overdue debt must be repaid before borrowing"));
            }
        }
        let capital = i128::from(company.total_shares) * i128::from(company.price_per_share);
        if capital <= 0 {
            return Err(anyhow!("company capital must be positive"));
        }
        let credit_limit = i64::try_from(
            (capital * i128::from(DEBT_MAX_PCT_NUMERATOR) / i128::from(RATE_DENOMINATOR))
                .min(i128::from(DEBT_MAX_AMOUNT)),
        )
        .map_err(|_| anyhow!("credit limit overflow"))?;
        if amount > credit_limit {
            return Err(anyhow!("loan exceeds company credit limit"));
        }
        ensure_lend_pool(&mut tx).await?;
        let pool_result =
            sqlx::query("UPDATE biz_lend_pool SET balance=balance-? WHERE id=1 AND balance>=?")
                .bind(amount)
                .bind(amount)
                .execute(&mut *tx)
                .await?;
        if pool_result.rows_affected() != 1 {
            return Err(anyhow!("system lending pool has insufficient funds"));
        }
        let cash_result = sqlx::query("UPDATE companies SET cash=cash+? WHERE id=? AND cash<=?")
            .bind(amount)
            .bind(company.id)
            .bind(i64::MAX - amount)
            .execute(&mut *tx)
            .await?;
        if cash_result.rows_affected() != 1 {
            return Err(anyhow!("company cash balance overflow"));
        }
        sqlx::query(
            "INSERT INTO biz_debt(
                 company_id,amount,daily_pay,days_left,last_accrued_day
             ) VALUES(?,?,0,?,?)
         ON CONFLICT(company_id) DO UPDATE SET
           amount=excluded.amount, days_left=excluded.days_left,
           last_accrued_day=excluded.last_accrued_day",
        )
        .bind(company.id)
        .bind(amount)
        .bind(DEBT_TERM_DAYS)
        .bind((now / 86_400.0).floor() as i64)
        .execute(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO biz_debt_log(company_id,amount,rate,opened_at) VALUES(?,?,?,?)")
            .bind(company.id)
            .bind(amount)
            .bind(DEBT_DAILY_RATE_NUMERATOR as f64 / RATE_DENOMINATOR as f64)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn apply_debt_interest(
        &self,
        company_id: i64,
        now: f64,
    ) -> Result<Option<(i64, i64)>> {
        if !now.is_finite() || now < 0.0 {
            return Err(anyhow!(
                "debt-interest timestamp must be finite and nonnegative"
            ));
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let cash: Option<i64> = sqlx::query_scalar("SELECT cash FROM companies WHERE id=?")
            .bind(company_id)
            .fetch_optional(&mut *tx)
            .await?;
        let Some(cash) = cash else {
            tx.rollback().await?;
            return Ok(None);
        };
        let Some(result) =
            apply_debt_interest_in_tx(&mut tx, company_id, (now / 86_400.0).floor() as i64, cash)
                .await?
        else {
            tx.rollback().await?;
            return Ok(None);
        };
        tx.commit().await?;
        Ok(Some((result.interest, result.paid)))
    }

    pub async fn repay_company(
        &self,
        owner_id: i64,
        company_name: &str,
        requested: i64,
        now: f64,
    ) -> Result<(i64, i64)> {
        if requested <= 0 {
            return Err(anyhow!("repayment amount must be positive"));
        }
        if !now.is_finite() || now < 0.0 {
            return Err(anyhow!(
                "repayment timestamp must be finite and nonnegative"
            ));
        }
        let existing_company = self
            .company(company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        require_owner(&existing_company, owner_id, "repay debt")?;
        let outstanding: i64 = sqlx::query_scalar(
            "SELECT COALESCE((SELECT amount FROM biz_debt WHERE company_id=?),0)",
        )
        .bind(existing_company.id)
        .fetch_one(&self.pool)
        .await?;
        if outstanding <= 0 {
            return Err(anyhow!("company has no debt"));
        }
        self.apply_debt_interest(existing_company.id, now).await?;

        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let company = company_in_tx(&mut tx, company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        require_owner(&company, owner_id, "repay debt")?;
        let debt: i64 = sqlx::query_scalar("SELECT amount FROM biz_debt WHERE company_id=?")
            .bind(company.id)
            .fetch_optional(&mut *tx)
            .await?
            .unwrap_or(0);
        if debt <= 0 {
            tx.commit().await?;
            return Ok((0, 0));
        }
        let payment = requested.min(debt);
        debit_user(&mut tx, owner_id, payment, now, "repay company debt").await?;
        ensure_lend_pool(&mut tx).await?;
        let pool_result =
            sqlx::query("UPDATE biz_lend_pool SET balance=balance+? WHERE id=1 AND balance<=?")
                .bind(payment)
                .bind(i64::MAX - payment)
                .execute(&mut *tx)
                .await?;
        if pool_result.rows_affected() != 1 {
            return Err(anyhow!("lending pool balance overflow"));
        }
        let remaining = debt - payment;
        sqlx::query("UPDATE biz_debt SET amount=?,days_left=0 WHERE company_id=?")
            .bind(remaining)
            .bind(company.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok((payment, remaining))
    }

    pub async fn debt(&self, company_name: &str) -> Result<Option<BusinessDebt>> {
        let company = self
            .company(company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        sqlx::query_as("SELECT amount,daily_pay,days_left FROM biz_debt WHERE company_id=?")
            .bind(company.id)
            .fetch_optional(&self.pool)
            .await
            .map_err(Into::into)
    }

    pub async fn financial_report(
        &self,
        company_name: &str,
        days: i64,
        now: f64,
    ) -> Result<FinancialReport> {
        let company = self
            .company(company_name)
            .await?
            .ok_or_else(|| anyhow!("company does not exist"))?;
        let days = days.clamp(1, 90);
        let day = (now / 86_400.0) as i64;
        let (runs, revenue, cost, profit, tax): (i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT COUNT(*),COALESCE(SUM(revenue),0),COALESCE(SUM(cost),0),
                        COALESCE(SUM(profit),0),COALESCE(SUM(tax),0)
                 FROM biz_history WHERE company_id=? AND day>?",
        )
        .bind(company.id)
        .bind(day - days)
        .fetch_one(&self.pool)
        .await?;
        let (debt, days_left): (i64, i64) =
            sqlx::query_as("SELECT amount,days_left FROM biz_debt WHERE company_id=?")
                .bind(company.id)
                .fetch_optional(&self.pool)
                .await?
                .unwrap_or((0, 0));
        let payroll: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(salary),0) FROM biz_staff
             WHERE company_id=? AND active=1",
        )
        .bind(company.id)
        .fetch_one(&self.pool)
        .await?;
        Ok(FinancialReport {
            company: company.name,
            total_shares: company.total_shares,
            price_per_share: company.price_per_share,
            cash: company.cash,
            runs,
            revenue,
            cost,
            profit,
            tax,
            debt,
            days_left,
            payroll,
        })
    }
}

async fn reprice_listed_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    company_id: i64,
    profit: i64,
    capital: i64,
) -> Result<Option<(i64, i64)>> {
    let listed: Option<i64> = sqlx::query_scalar("SELECT listed FROM biz_meta WHERE company_id=?")
        .bind(company_id)
        .fetch_optional(&mut **tx)
        .await?;
    if !listed.is_some_and(|value| value > 0) {
        return Ok(None);
    }
    let old_price: Option<i64> =
        sqlx::query_scalar("SELECT price_per_share FROM companies WHERE id=?")
            .bind(company_id)
            .fetch_optional(&mut **tx)
            .await?;
    let Some(old_price) = old_price.filter(|price| *price > 0) else {
        return Ok(None);
    };
    let ratio = if capital > 0 {
        profit as f64 / capital as f64
    } else {
        0.0
    };
    let change_pct = (ratio.clamp(-0.10, 0.10) * 100.0) as i64;
    let new_price = i64::try_from(i128::from(old_price) * i128::from(100 + change_pct) / 100)
        .map_err(|_| anyhow!("repriced share value overflow"))?
        .max(1);
    sqlx::query("UPDATE companies SET price_per_share=? WHERE id=?")
        .bind(new_price)
        .bind(company_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("UPDATE biz_listing SET price=?,change_pct=? WHERE company_id=?")
        .bind(new_price)
        .bind(change_pct)
        .bind(company_id)
        .execute(&mut **tx)
        .await?;
    Ok(Some((new_price, change_pct)))
}

fn industry_terms(key: &str) -> (&'static str, f64, f64, f64) {
    INDUSTRY_CATALOG
        .iter()
        .find(|(industry, _, _, _, _)| *industry == key)
        .map(|(_, name, rate, cost, risk)| (*name, *rate, *cost, *risk))
        .unwrap_or(("Services and consulting", 0.010, 0.25, 0.12))
}

fn is_supported_industry(key: &str) -> bool {
    INDUSTRY_CATALOG
        .iter()
        .any(|(industry, _, _, _, _)| *industry == key)
}

fn company_founding_cost(timestamp: f64) -> Result<i64> {
    if !timestamp.is_finite() || timestamp < 0.0 || timestamp >= i64::MAX as f64 {
        return Err(anyhow!("company timestamp is outside the supported range"));
    }
    let local_date = Local
        .timestamp_opt(timestamp as i64, 0)
        .single()
        .ok_or_else(|| anyhow!("company timestamp is outside the supported date range"))?;
    let seed = local_date
        .format("%Y%m%d")
        .to_string()
        .parse::<u32>()
        .map_err(|error| anyhow!("invalid local company date seed: {error}"))?;
    let mut random = PythonRandom::from_int(seed);
    Ok(random.randint(COMPANY_FOUNDING_COST_MIN, COMPANY_FOUNDING_COST_MAX))
}

fn contract_boost(kind: &str) -> f64 {
    match kind {
        "marketing" => 1.20,
        "keetoan" => 1.18,
        "luat" => 1.15,
        "congnghe" => 1.25,
        _ => 1.0,
    }
}

fn business_daily_shock(company_id: i64, day: i64, industry_key: &str, risk: f64) -> f64 {
    let seed = format!("{company_id}-{day}-{industry_key}");
    1.0 + PythonRandom::from_text(&seed).uniform(-risk, risk)
}

fn checked_amount_i128(value: i128, label: &str) -> Result<i64> {
    if value < 0 {
        return Err(anyhow!("{label} must not be negative"));
    }
    i64::try_from(value).map_err(|_| anyhow!("{label} exceeds the supported range"))
}

async fn company_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    name: &str,
) -> Result<Option<BusinessCompany>> {
    sqlx::query_as::<_, BusinessCompany>(
        "SELECT id, name, owner_id, total_shares, price_per_share, cash
         FROM companies WHERE lower(name)=lower(?)",
    )
    .bind(name.trim())
    .fetch_optional(&mut **tx)
    .await
    .map_err(Into::into)
}

async fn record_business_transaction(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    user_id: i64,
    amount: i64,
    now: f64,
    note: &str,
) -> Result<()> {
    record_transaction_with_kind(tx, user_id, amount, now, note, "business").await
}

async fn record_transaction_with_kind(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    user_id: i64,
    amount: i64,
    now: f64,
    note: &str,
    kind: &str,
) -> Result<()> {
    let balance: i64 = sqlx::query_scalar("SELECT balance FROM users WHERE user_id=?")
        .bind(user_id)
        .fetch_one(&mut **tx)
        .await?;
    sqlx::query(
        "INSERT INTO transactions(user_id,kind,amount,balance_after,created_at,note)
         VALUES(?,?,?,?,?,?)",
    )
    .bind(user_id)
    .bind(kind)
    .bind(amount)
    .bind(balance)
    .bind(now)
    .bind(note.chars().take(60).collect::<String>())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn ensure_lend_pool(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>) -> Result<()> {
    sqlx::query("INSERT OR IGNORE INTO biz_lend_pool(id,balance) VALUES(1,?)")
        .bind(LEND_POOL_SEED)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn debit_user(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    user_id: i64,
    amount: i64,
    now: f64,
    note: &str,
) -> Result<()> {
    AtomicBalanceRepository::apply_delta(tx, user_id, -amount, "business_debit", note, None)
        .await?;
    record_business_transaction(tx, user_id, -amount, now, note).await
}

async fn credit_user(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    user_id: i64,
    amount: i64,
    now: f64,
    note: &str,
) -> Result<()> {
    credit_user_with_kind(tx, user_id, amount, now, note, "business").await
}

async fn credit_user_with_kind(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    user_id: i64,
    amount: i64,
    now: f64,
    note: &str,
    kind: &str,
) -> Result<()> {
    if amount <= 0 {
        return Ok(());
    }
    sqlx::query("INSERT OR IGNORE INTO users(user_id) VALUES(?)")
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    AtomicBalanceRepository::apply_delta(tx, user_id, amount, kind, note, None).await?;
    record_transaction_with_kind(tx, user_id, amount, now, note, kind).await
}

async fn apply_debt_interest_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    company_id: i64,
    current_day: i64,
    cash: i64,
) -> Result<Option<DebtInterestResult>> {
    let Some((stored_amount, stored_days_left, stored_last_accrued_day)) =
        sqlx::query_as::<_, (i64, i64, i64)>(
            "SELECT amount,days_left,last_accrued_day
             FROM biz_debt WHERE company_id=?",
        )
        .bind(company_id)
        .fetch_optional(&mut **tx)
        .await?
    else {
        return Ok(None);
    };
    if stored_amount <= 0 {
        return Ok(None);
    }
    let latest_opened_at: Option<f64> = sqlx::query_scalar(
        "SELECT CAST(opened_at AS REAL) FROM biz_debt_log
         WHERE company_id=? ORDER BY id DESC LIMIT 1",
    )
    .bind(company_id)
    .fetch_optional(&mut **tx)
    .await?;
    let last_accrued_day =
        match latest_opened_at.filter(|opened_at| opened_at.is_finite() && *opened_at > 0.0) {
            Some(opened_at) => stored_last_accrued_day
                .max((opened_at / 86_400.0).floor() as i64)
                .max(0),
            None if stored_last_accrued_day <= 0 => current_day,
            None => stored_last_accrued_day,
        };
    let elapsed_days = current_day.saturating_sub(last_accrued_day);
    if elapsed_days <= 0 {
        if last_accrued_day > stored_last_accrued_day {
            sqlx::query(
                "UPDATE biz_debt SET last_accrued_day=?
                 WHERE company_id=? AND last_accrued_day=?",
            )
            .bind(last_accrued_day)
            .bind(company_id)
            .bind(stored_last_accrued_day)
            .execute(&mut **tx)
            .await?;
            return Ok(Some(DebtInterestResult {
                interest: 0,
                paid: 0,
                cash,
            }));
        }
        return Ok(None);
    }

    let mut new_amount = stored_amount;
    let mut days_left = stored_days_left.max(0);
    let mut interest = 0_i64;
    for _ in 0..elapsed_days {
        let rate_numerator = if days_left > 0 {
            DEBT_DAILY_RATE_NUMERATOR
        } else {
            DEBT_OVERDUE_DAILY_NUMERATOR
        };
        let daily_interest = i64::try_from(
            i128::from(new_amount) * i128::from(rate_numerator) / i128::from(RATE_DENOMINATOR),
        )
        .map_err(|_| anyhow!("interest amount overflow"))?;
        if daily_interest == 0 && days_left == 0 {
            break;
        }
        new_amount = new_amount
            .checked_add(daily_interest)
            .ok_or_else(|| anyhow!("debt balance overflow"))?;
        interest = interest
            .checked_add(daily_interest)
            .ok_or_else(|| anyhow!("cumulative interest overflow"))?;
        days_left = days_left.saturating_sub(1).max(0);
    }
    let paid = cash.max(0).min(new_amount);
    let remaining_cash = cash
        .checked_sub(paid)
        .ok_or_else(|| anyhow!("company cash overflow while paying debt"))?;
    if paid > 0 {
        let company_update = sqlx::query("UPDATE companies SET cash=cash-? WHERE id=? AND cash>=?")
            .bind(paid)
            .bind(company_id)
            .bind(paid)
            .execute(&mut **tx)
            .await?;
        if company_update.rows_affected() != 1 {
            return Err(anyhow!("company cash changed during debt payment"));
        }
    }
    let debt_update = sqlx::query(
        "UPDATE biz_debt SET amount=?,days_left=?,last_accrued_day=? WHERE company_id=?",
    )
    .bind(new_amount - paid)
    .bind(days_left)
    .bind(current_day)
    .bind(company_id)
    .execute(&mut **tx)
    .await?;
    if debt_update.rows_affected() != 1 {
        return Err(anyhow!("debt record disappeared during interest accrual"));
    }
    if paid > 0 {
        ensure_lend_pool(tx).await?;
        let pool_result =
            sqlx::query("UPDATE biz_lend_pool SET balance=balance+? WHERE id=1 AND balance<=?")
                .bind(paid)
                .bind(i64::MAX - paid)
                .execute(&mut **tx)
                .await?;
        if pool_result.rows_affected() != 1 {
            return Err(anyhow!("lending pool balance overflow"));
        }
    }
    Ok(Some(DebtInterestResult {
        interest,
        paid,
        cash: remaining_cash,
    }))
}

fn require_owner(company: &BusinessCompany, user_id: i64, action: &str) -> Result<()> {
    if company.owner_id != user_id {
        return Err(anyhow!("only the company chair may {action}"));
    }
    Ok(())
}

pub fn contract_terms(kind: &str) -> Option<(i64, i64)> {
    match kind.to_ascii_lowercase().as_str() {
        "marketing" => Some((30_000_000, 7)),
        "keetoan" => Some((50_000_000, 7)),
        "luat" => Some((70_000_000, 7)),
        "congnghe" => Some((100_000_000, 7)),
        _ => None,
    }
}

const BUSINESS_SCHEMA: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS users (
        user_id INTEGER PRIMARY KEY,
        balance INTEGER NOT NULL DEFAULT 0,
        bank INTEGER NOT NULL DEFAULT 0
    )",
    "CREATE TABLE IF NOT EXISTS companies (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT UNIQUE NOT NULL,
        owner_id INTEGER NOT NULL,
        total_shares INTEGER NOT NULL DEFAULT 1000,
        price_per_share INTEGER NOT NULL,
        cash INTEGER NOT NULL DEFAULT 0,
        created_at REAL NOT NULL DEFAULT 0
    )",
    "CREATE TABLE IF NOT EXISTS shares (
        user_id INTEGER NOT NULL,
        company_id INTEGER NOT NULL,
        amount INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY(user_id, company_id)
    )",
    "CREATE TABLE IF NOT EXISTS transactions (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        user_id INTEGER NOT NULL,
        kind TEXT NOT NULL,
        amount INTEGER NOT NULL,
        balance_after INTEGER NOT NULL,
        created_at REAL NOT NULL,
        note TEXT DEFAULT ''
    )",
    "CREATE TABLE IF NOT EXISTS biz_meta (
        company_id INTEGER PRIMARY KEY,
        industry TEXT NOT NULL DEFAULT 'dichvu',
        last_tick REAL NOT NULL DEFAULT 0,
        created_at REAL NOT NULL DEFAULT 0,
        reputation INTEGER NOT NULL DEFAULT 0,
        tax_paid INTEGER NOT NULL DEFAULT 0,
        total_earned INTEGER NOT NULL DEFAULT 0,
        listed INTEGER NOT NULL DEFAULT 0
    )",
    "CREATE TABLE IF NOT EXISTS biz_staff (
        company_id INTEGER NOT NULL,
        user_id INTEGER NOT NULL,
        role TEXT NOT NULL,
        salary INTEGER NOT NULL DEFAULT 0,
        joined_at REAL NOT NULL DEFAULT 0,
        active INTEGER NOT NULL DEFAULT 1,
        PRIMARY KEY(company_id, user_id)
    )",
    "CREATE TABLE IF NOT EXISTS biz_board (
        company_id INTEGER PRIMARY KEY,
        chair_id INTEGER NOT NULL,
        elected_at REAL NOT NULL DEFAULT 0
    )",
    "CREATE TABLE IF NOT EXISTS biz_votes (
        company_id INTEGER NOT NULL,
        voter_id INTEGER NOT NULL,
        candidate INTEGER NOT NULL,
        voted_on INTEGER NOT NULL,
        PRIMARY KEY(company_id, voter_id)
    )",
    "CREATE TABLE IF NOT EXISTS biz_contract (
        company_id INTEGER PRIMARY KEY,
        kind TEXT NOT NULL,
        until REAL NOT NULL,
        cost INTEGER NOT NULL DEFAULT 0
    )",
    "CREATE TABLE IF NOT EXISTS biz_debt (
        company_id INTEGER PRIMARY KEY,
        amount INTEGER NOT NULL DEFAULT 0,
        daily_pay INTEGER NOT NULL DEFAULT 0,
        days_left INTEGER NOT NULL DEFAULT 0,
        last_accrued_day INTEGER NOT NULL DEFAULT 0
    )",
    "CREATE TABLE IF NOT EXISTS biz_lend_pool (
        id INTEGER PRIMARY KEY CHECK(id = 1),
        balance INTEGER NOT NULL DEFAULT 0
    )",
    "CREATE TABLE IF NOT EXISTS biz_debt_log (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        company_id INTEGER NOT NULL,
        amount INTEGER NOT NULL,
        rate REAL NOT NULL DEFAULT 0,
        opened_at REAL NOT NULL DEFAULT 0
    )",
    "CREATE TABLE IF NOT EXISTS biz_preferred (
        company_id INTEGER NOT NULL,
        user_id INTEGER NOT NULL,
        shares INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY(company_id, user_id)
    )",
    "CREATE TABLE IF NOT EXISTS biz_esop (
        company_id INTEGER NOT NULL,
        user_id INTEGER NOT NULL,
        shares INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY(company_id, user_id)
    )",
    "CREATE TABLE IF NOT EXISTS biz_listing (
        company_id INTEGER PRIMARY KEY,
        listed_at REAL NOT NULL,
        price INTEGER NOT NULL,
        change_pct INTEGER NOT NULL DEFAULT 0
    )",
    "CREATE TABLE IF NOT EXISTS biz_history (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        company_id INTEGER NOT NULL,
        day INTEGER NOT NULL,
        revenue INTEGER NOT NULL,
        cost INTEGER NOT NULL,
        profit INTEGER NOT NULL,
        tax INTEGER NOT NULL DEFAULT 0
    )",
    "CREATE TABLE IF NOT EXISTS biz_raid (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        target_id INTEGER NOT NULL,
        bidder_id INTEGER NOT NULL,
        bidder_company INTEGER NOT NULL,
        bid_price INTEGER NOT NULL,
        until REAL NOT NULL,
        cancelled INTEGER NOT NULL DEFAULT 0
    )",
    "CREATE TABLE IF NOT EXISTS biz_takeover (
        company_id INTEGER PRIMARY KEY,
        by_company INTEGER NOT NULL,
        at REAL NOT NULL DEFAULT 0
    )",
    "CREATE INDEX IF NOT EXISTS idx_biz_debt_log ON biz_debt_log(company_id, opened_at)",
    "CREATE INDEX IF NOT EXISTS idx_biz_history ON biz_history(company_id, day)",
];

pub async fn ensure_business_schema(pool: &SqlitePool) -> Result<()> {
    for statement in BUSINESS_SCHEMA {
        sqlx::query(sqlx::AssertSqlSafe(*statement))
            .execute(pool)
            .await?;
    }

    let columns = sqlx::query("PRAGMA table_info(biz_meta)")
        .fetch_all(pool)
        .await?;
    let has_listed = columns.iter().any(|row| {
        row.try_get::<String, _>("name")
            .map(|name| name == "listed")
            .unwrap_or(false)
    });
    if !has_listed {
        sqlx::query("ALTER TABLE biz_meta ADD COLUMN listed INTEGER NOT NULL DEFAULT 0")
            .execute(pool)
            .await?;
    }
    let debt_columns = sqlx::query("PRAGMA table_info(biz_debt)")
        .fetch_all(pool)
        .await?;
    let has_last_accrued_day = debt_columns.iter().any(|row| {
        row.try_get::<String, _>("name")
            .map(|name| name == "last_accrued_day")
            .unwrap_or(false)
    });
    if !has_last_accrued_day {
        sqlx::query(
            "ALTER TABLE biz_debt
             ADD COLUMN last_accrued_day INTEGER NOT NULL DEFAULT 0",
        )
        .execute(pool)
        .await?;
        let current_day: i64 =
            sqlx::query_scalar("SELECT CAST(strftime('%s','now') / 86400 AS INTEGER)")
                .fetch_one(pool)
                .await?;
        sqlx::query(
            "UPDATE biz_debt
             SET days_left=CASE
                     WHEN days_left>0 AND CAST((
                         SELECT opened_at FROM biz_debt_log
                         WHERE biz_debt_log.company_id=biz_debt.company_id
                         ORDER BY id DESC LIMIT 1
                     ) AS REAL)>0 THEN MIN(
                         days_left,
                         MAX(0, ? - MAX(0, ? - CAST((
                             SELECT opened_at FROM biz_debt_log
                             WHERE biz_debt_log.company_id=biz_debt.company_id
                             ORDER BY id DESC LIMIT 1
                         ) / 86400 AS INTEGER)))
                     )
                     ELSE days_left
                 END,
                 last_accrued_day=?",
        )
        .bind(DEBT_TERM_DAYS)
        .bind(current_day)
        .bind(current_day)
        .execute(pool)
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use chrono::{Local, TimeZone};
    use sqlx::Row;

    use crate::open_sqlite_db;

    use super::{
        business_daily_shock, company_founding_cost, ensure_business_schema, BusinessRepository,
        IPO_MIN_CAPITAL,
    };

    #[test]
    fn company_founding_cost_matches_python_seed_for_local_date() {
        let timestamp = Local
            .with_ymd_and_hms(2026, 11, 14, 12, 0, 0)
            .single()
            .expect("local test date should exist")
            .timestamp() as f64;
        assert_eq!(company_founding_cost(timestamp).unwrap(), 637_598_246);
    }

    #[test]
    fn daily_revenue_shock_matches_python_text_seed() {
        assert_eq!(
            business_daily_shock(1, 20_000, "dichvu", 0.12),
            1.090_691_569_508_526_8
        );
    }

    #[tokio::test]
    async fn business_schema_is_idempotent_and_creates_required_tables() {
        let pool = open_sqlite_db("sqlite::memory:")
            .await
            .expect("database should open");
        ensure_business_schema(&pool)
            .await
            .expect("schema should initialize");
        ensure_business_schema(&pool)
            .await
            .expect("schema should be idempotent");

        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name LIKE 'biz_%'",
        )
        .fetch_one(&pool)
        .await
        .expect("business tables should be queryable");
        assert_eq!(count, 14);
    }

    #[tokio::test]
    async fn business_schema_migrates_existing_python_meta_table() {
        let pool = open_sqlite_db("sqlite::memory:")
            .await
            .expect("database should open");
        sqlx::query(
            "CREATE TABLE biz_meta (
                company_id INTEGER PRIMARY KEY,
                industry TEXT NOT NULL DEFAULT 'dichvu',
                last_tick REAL NOT NULL DEFAULT 0,
                created_at REAL NOT NULL DEFAULT 0,
                reputation INTEGER NOT NULL DEFAULT 0,
                tax_paid INTEGER NOT NULL DEFAULT 0,
                total_earned INTEGER NOT NULL DEFAULT 0
            )",
        )
        .execute(&pool)
        .await
        .expect("legacy meta table should be created");

        ensure_business_schema(&pool)
            .await
            .expect("listed compatibility migration should run");
        let listed = sqlx::query("PRAGMA table_info(biz_meta)")
            .fetch_all(&pool)
            .await
            .expect("meta columns should be readable")
            .iter()
            .any(|row| row.try_get::<String, _>("name").unwrap() == "listed");
        assert!(listed);

        let inserted = sqlx::query("INSERT INTO biz_meta(company_id) VALUES(7)")
            .execute(&pool)
            .await
            .expect("legacy rows should accept the new defaulted column");
        assert_eq!(inserted.rows_affected(), 1);
        let listed: i64 = sqlx::query("SELECT listed FROM biz_meta WHERE company_id=7")
            .fetch_one(&pool)
            .await
            .unwrap()
            .get("listed");
        assert_eq!(listed, 0);
    }

    #[tokio::test]
    async fn business_schema_backfills_legacy_debt_accrual_day() {
        let pool = open_sqlite_db("sqlite::memory:")
            .await
            .expect("database should open");
        sqlx::query(
            "CREATE TABLE biz_debt (
                company_id INTEGER PRIMARY KEY,
                amount INTEGER NOT NULL DEFAULT 0,
                daily_pay INTEGER NOT NULL DEFAULT 0,
                days_left INTEGER NOT NULL DEFAULT 0
            )",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "CREATE TABLE biz_debt_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                company_id INTEGER NOT NULL,
                amount INTEGER NOT NULL,
                rate REAL NOT NULL DEFAULT 0,
                opened_at REAL NOT NULL DEFAULT 0
            )",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO biz_debt(company_id,amount,days_left)
             VALUES(3,1000,25),(4,1000,30),(5,1000,8),(6,1000,8)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO biz_debt_log(company_id,amount,opened_at)
             VALUES(3,1000,172800),
                   (4,1000,(CAST(strftime('%s','now') / 86400 AS INTEGER)-5)*86400),
                   (5,1000,0),
                   (6,1000,(CAST(strftime('%s','now') / 86400 AS INTEGER)-20)*86400),
                   (6,1000,0)",
        )
        .execute(&pool)
        .await
        .unwrap();

        let current_day: i64 =
            sqlx::query_scalar("SELECT CAST(strftime('%s','now') / 86400 AS INTEGER)")
                .fetch_one(&pool)
                .await
                .unwrap();
        ensure_business_schema(&pool).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT last_accrued_day FROM biz_debt WHERE company_id=3"
            )
            .fetch_one(&pool)
            .await
            .unwrap(),
            current_day
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT days_left FROM biz_debt WHERE company_id=3")
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT days_left FROM biz_debt WHERE company_id=4")
                .fetch_one(&pool)
                .await
                .unwrap(),
            25
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT days_left FROM biz_debt WHERE company_id=5")
                .fetch_one(&pool)
                .await
                .unwrap(),
            8
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT days_left FROM biz_debt WHERE company_id=6")
                .fetch_one(&pool)
                .await
                .unwrap(),
            8
        );
        ensure_business_schema(&pool).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT last_accrued_day FROM biz_debt WHERE company_id=3"
            )
            .fetch_one(&pool)
            .await
            .unwrap(),
            current_day
        );
    }

    async fn seeded_repository() -> BusinessRepository {
        let pool = open_sqlite_db("sqlite::memory:")
            .await
            .expect("database should open");
        let repository = BusinessRepository::new(pool.clone());
        repository
            .ensure_schema()
            .await
            .expect("business schema should initialize");
        sqlx::query(
            "INSERT INTO companies(name,owner_id,total_shares,price_per_share,cash,created_at)
             VALUES('A',1,1000,10000000,10000000000,0),
                   ('B',2,1000,10000000,0,0)",
        )
        .execute(&pool)
        .await
        .expect("companies should be seeded");
        repository
    }

    #[tokio::test]
    async fn legacy_company_investment_dividend_and_sale_move_balances_atomically() {
        let repository = seeded_repository().await;
        sqlx::query("INSERT INTO users(user_id,balance) VALUES(1,20000000000),(9,20000000000)")
            .execute(&repository.pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO shares(user_id,company_id,amount) VALUES(1,1,1000)")
            .execute(&repository.pool)
            .await
            .unwrap();

        let investment = repository
            .invest_company(9, "A", 10_010_000_000, 1_000.0)
            .await
            .unwrap();
        assert_eq!(investment.shares, 1_001);
        assert_eq!(investment.cost, 10_010_000_000);
        assert_eq!(investment.new_owner, Some(9));
        assert_eq!(repository.company("A").await.unwrap().unwrap().owner_id, 9);
        assert_eq!(repository.shares_held(9, "A").await.unwrap(), 1_001);

        let dividend = repository
            .pay_company_dividend(9, "A", 2_000.0)
            .await
            .unwrap();
        assert_eq!(dividend.holder_count, 2);
        assert_eq!(dividend.distributed, 20_010_000_000);
        assert_eq!(repository.company("A").await.unwrap().unwrap().cash, 0);

        let sale = repository
            .sell_company(9, 1, "A", 1_000_000, 3_000.0)
            .await
            .unwrap();
        assert_eq!(sale.buyer_id, 1);
        assert_eq!(sale.price, 1_000_000);
        assert_eq!(repository.company("A").await.unwrap().unwrap().owner_id, 1);
        assert_eq!(repository.shares_held(9, "A").await.unwrap(), 0);
        assert_eq!(repository.shares_held(1, "A").await.unwrap(), 2_001);
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT balance FROM users WHERE user_id=9")
                .fetch_one(&repository.pool)
                .await
                .unwrap(),
            20_001_000_000
        );
    }

    #[tokio::test]
    async fn legacy_company_transaction_failures_leave_money_and_ownership_unchanged() {
        let repository = seeded_repository().await;
        sqlx::query("INSERT INTO users(user_id,balance) VALUES(1,100),(9,100)")
            .execute(&repository.pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO shares(user_id,company_id,amount) VALUES(1,1,1000)")
            .execute(&repository.pool)
            .await
            .unwrap();

        assert!(repository
            .invest_company(9, "A", 20_000_000, 1_000.0)
            .await
            .is_err());
        assert!(repository
            .sell_company(1, 9, "A", 1_000, 1_000.0)
            .await
            .is_err());
        assert!(repository
            .pay_company_dividend(9, "A", 1_000.0)
            .await
            .is_err());
        assert_eq!(repository.company("A").await.unwrap().unwrap().owner_id, 1);
        assert_eq!(
            repository.company("A").await.unwrap().unwrap().cash,
            10_000_000_000
        );
        assert_eq!(
            repository.company("A").await.unwrap().unwrap().total_shares,
            1_000
        );
        assert_eq!(repository.shares_held(1, "A").await.unwrap(), 1_000);
        assert_eq!(repository.shares_held(9, "A").await.unwrap(), 0);
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT balance FROM users WHERE user_id=9")
                .fetch_one(&repository.pool)
                .await
                .unwrap(),
            100
        );

        sqlx::query("UPDATE companies SET cash=4999999 WHERE id=1")
            .execute(&repository.pool)
            .await
            .unwrap();
        assert!(repository
            .pay_company_dividend(1, "A", 2_000.0)
            .await
            .is_err());
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT balance FROM users WHERE user_id=1")
                .fetch_one(&repository.pool)
                .await
                .unwrap(),
            100
        );
    }

    #[tokio::test]
    async fn zero_opened_at_uses_a_conservative_accrual_baseline() {
        let repository = seeded_repository().await;
        sqlx::query(
            "INSERT INTO biz_debt(company_id,amount,days_left,last_accrued_day)
             VALUES(1,1000,8,0)",
        )
        .execute(&repository.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO biz_debt_log(company_id,amount,rate,opened_at)
             VALUES(1,1000,0.0015,172800),(1,1000,0.0015,0)",
        )
        .execute(&repository.pool)
        .await
        .unwrap();

        let now: f64 = 2_000_000_000.0;
        let current_day = (now / 86_400.0).floor() as i64;
        assert_eq!(
            repository.apply_debt_interest(1, now).await.unwrap(),
            Some((0, 0))
        );
        let (amount, days_left, last_accrued_day): (i64, i64, i64) = sqlx::query_as(
            "SELECT amount,days_left,last_accrued_day FROM biz_debt WHERE company_id=1",
        )
        .fetch_one(&repository.pool)
        .await
        .unwrap();
        assert_eq!(
            (amount, days_left, last_accrued_day),
            (1_000, 8, current_day)
        );
    }

    #[tokio::test]
    async fn company_creation_debits_real_wallet_and_uses_same_daily_capital() {
        let pool = open_sqlite_db("sqlite::memory:")
            .await
            .expect("database should open");
        let repository = BusinessRepository::new(pool.clone());
        repository.ensure_schema().await.unwrap();
        sqlx::query("INSERT INTO users(user_id,balance) VALUES(7,10000000000)")
            .execute(&pool)
            .await
            .unwrap();

        let first = repository
            .create_company(7, "North Star", 10_000_000_000, 1_000_000.0)
            .await
            .unwrap();
        assert!((500_000_000..=2_000_000_000).contains(&first.founding_cost));
        assert_eq!(first.company.total_shares, 1_000);
        assert_eq!(first.company.cash, first.founding_cost);
        assert_eq!(
            first.company.price_per_share,
            (first.founding_cost / 1_000).max(1_000)
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT balance FROM users WHERE user_id=7")
                .fetch_one(&pool)
                .await
                .unwrap(),
            10_000_000_000 - first.founding_cost
        );

        let same_day_cost = repository
            .create_company(7, "North Star Two", 10_000_000_000, 1_000_001.0)
            .await
            .unwrap()
            .founding_cost;
        assert_eq!(same_day_cost, first.founding_cost);
        assert!(repository
            .create_company(7, "north star", 10_000_000_000, 1_000_002.0)
            .await
            .is_err());
    }

    #[tokio::test]
    async fn company_creation_rejects_stale_wallet_balance_without_partial_rows() {
        let pool = open_sqlite_db("sqlite::memory:")
            .await
            .expect("database should open");
        let repository = BusinessRepository::new(pool.clone());
        repository.ensure_schema().await.unwrap();
        sqlx::query("INSERT INTO users(user_id,balance) VALUES(7,100)")
            .execute(&pool)
            .await
            .unwrap();

        assert!(repository
            .create_company(7, "No Funds", 5_000_000_000, 1_000_000.0)
            .await
            .is_err());
        let company_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM companies")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(company_count, 0);
    }

    #[tokio::test]
    async fn industry_and_staff_management_enforce_authorization_and_atomic_signing() {
        let repository = seeded_repository().await;
        assert!(repository
            .set_industry(2, "A", "congnghe", 1_000.0)
            .await
            .is_err());
        assert!(repository
            .set_industry(1, "A", "unsupported", 1_000.0)
            .await
            .is_err());
        assert_eq!(
            repository
                .set_industry(1, "A", "CONGNGHE", 1_000.0)
                .await
                .unwrap(),
            "congnghe"
        );
        sqlx::query("UPDATE biz_meta SET last_tick=? WHERE company_id=(SELECT id FROM companies WHERE name='A')")
            .bind(86_400.0 + 1_000.0)
            .execute(&repository.pool)
            .await
            .unwrap();
        assert!(repository
            .set_industry(1, "A", "yte", 86_400.0 + 2_000.0)
            .await
            .is_err());

        assert!(repository.hire(2, "A", 9, "cto", 2_000.0).await.is_err());
        assert!(repository.hire(1, "A", 1, "cfo", 2_000.0).await.is_err());
        assert!(repository.hire(1, "A", 9, "intern", 2_000.0).await.is_err());
        let hired = repository.hire(1, "A", 9, "cto", 2_000.0).await.unwrap();
        assert_eq!(hired.user_id, 9);
        assert_eq!(hired.role, "cto");
        let wallet: i64 = sqlx::query_scalar("SELECT balance FROM users WHERE user_id=9")
            .fetch_one(&repository.pool)
            .await
            .unwrap();
        assert_eq!(wallet, hired.salary / 4);
        let transaction_kind: String =
            sqlx::query_scalar("SELECT kind FROM transactions WHERE user_id=9")
                .fetch_one(&repository.pool)
                .await
                .unwrap();
        assert_eq!(transaction_kind, "company");
        assert!(repository.hire(1, "A", 9, "cto", 2_000.0).await.is_err());
        assert_eq!(repository.staff("A").await.unwrap(), vec![hired]);
        assert!(repository.fire(2, "A", 9).await.is_err());
        assert_eq!(repository.fire(1, "A", 9).await.unwrap(), "A");
        assert!(repository.staff("A").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn failed_hire_rolls_back_staff_and_signing_wallet_credit() {
        let repository = seeded_repository().await;
        sqlx::query("UPDATE companies SET cash=0 WHERE name='A'")
            .execute(&repository.pool)
            .await
            .unwrap();
        assert!(repository
            .hire(1, "A", 9, "nhanvien", 2_000.0)
            .await
            .is_err());
        assert!(repository.staff("A").await.unwrap().is_empty());
        let wallet_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE user_id=9")
            .fetch_one(&repository.pool)
            .await
            .unwrap();
        assert_eq!(wallet_count, 0);
    }

    #[tokio::test]
    async fn npc_buyback_is_cash_limited_taxed_and_atomic() {
        let repository = seeded_repository().await;
        sqlx::query("INSERT INTO users(user_id,balance) VALUES(3,1000)")
            .execute(&repository.pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO shares(user_id,company_id,amount) VALUES(3,1,100)")
            .execute(&repository.pool)
            .await
            .unwrap();

        sqlx::query("UPDATE companies SET cash=0 WHERE id=1")
            .execute(&repository.pool)
            .await
            .unwrap();
        assert!(repository
            .sell_shares_to_npc(3, "A", 100, 1_000.0)
            .await
            .is_err());
        assert_eq!(repository.shares_held(3, "A").await.unwrap(), 100);
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT balance FROM users WHERE user_id=3")
                .fetch_one(&repository.pool)
                .await
                .unwrap(),
            1_000
        );

        sqlx::query("UPDATE companies SET cash=1000000000 WHERE id=1")
            .execute(&repository.pool)
            .await
            .unwrap();
        let sale = repository
            .sell_shares_to_npc(3, "A", 100, 2_000.0)
            .await
            .unwrap();
        assert_eq!(sale.shares, 100);
        assert_eq!(sale.price_per_share, 6_500_000);
        assert_eq!(sale.gross, 650_000_000);
        assert_eq!(sale.tax, 32_500_000);
        assert_eq!(sale.payout, 617_500_000);
        assert_eq!(repository.shares_held(3, "A").await.unwrap(), 0);
        assert_eq!(
            repository.company("A").await.unwrap().unwrap().cash,
            350_000_000
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT balance FROM users WHERE user_id=3")
                .fetch_one(&repository.pool)
                .await
                .unwrap(),
            617_501_000
        );
        let kind: String = sqlx::query_scalar(
            "SELECT kind FROM transactions WHERE user_id=3 ORDER BY id DESC LIMIT 1",
        )
        .fetch_one(&repository.pool)
        .await
        .unwrap();
        assert_eq!(kind, "company");
    }

    #[tokio::test]
    async fn shareholder_election_updates_daily_tally_and_overview_defaults() {
        let repository = seeded_repository().await;
        sqlx::query(
            "INSERT INTO shares(user_id,company_id,amount) VALUES(10,1,100),(11,1,50),(12,1,10)",
        )
        .execute(&repository.pool)
        .await
        .unwrap();

        assert!(repository.elect_chair(10, "A", 10, 1_000.0).await.is_err());
        assert!(repository.elect_chair(10, "A", 99, 1_000.0).await.is_err());
        let first = repository.elect_chair(10, "A", 11, 1_000.0).await.unwrap();
        assert_eq!(first.leader, Some((11, 1)));
        let second = repository.elect_chair(12, "A", 11, 1_100.0).await.unwrap();
        assert_eq!(second.leader, Some((11, 2)));
        let changed_vote = repository.elect_chair(10, "A", 12, 1_200.0).await.unwrap();
        assert_eq!(
            changed_vote
                .tally
                .iter()
                .map(|(_, votes)| votes)
                .sum::<i64>(),
            2
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM biz_votes WHERE company_id=1 AND voter_id=10"
            )
            .fetch_one(&repository.pool)
            .await
            .unwrap(),
            1
        );
        let board = repository.board("A").await.unwrap();
        assert_eq!(board.chair_id, Some(11));
        assert_eq!(board.holders[0], (10, 100));

        let overview = repository.overview("A").await.unwrap();
        assert_eq!(overview.industry, "dichvu");
        assert_eq!(overview.staff_count, 0);
        assert_eq!(overview.owner_id, 1);
        assert_eq!(overview.total_shares, 1_000);
    }

    #[tokio::test]
    async fn contract_purchase_is_owner_only_and_spends_company_cash_atomically() {
        let repository = seeded_repository().await;
        assert!(repository
            .buy_contract(2, "A", "marketing", 1_000.0)
            .await
            .is_err());
        assert!(repository
            .buy_contract(1, "A", "LuAt", 1_000.0)
            .await
            .is_ok());
        let company = repository.company("a").await.unwrap().unwrap();
        assert_eq!(company.cash, 9_930_000_000);
        assert_eq!(
            repository.contract("A").await.unwrap().unwrap().kind,
            "luat"
        );
    }

    #[tokio::test]
    async fn ipo_requires_capital_and_only_applies_once() {
        let repository = seeded_repository().await;
        let pool = repository.pool.clone();
        sqlx::query("UPDATE companies SET price_per_share=100 WHERE id=1")
            .execute(&pool)
            .await
            .unwrap();
        assert!(repository.ipo(1, "A", 10.0).await.is_err());
        assert_eq!(IPO_MIN_CAPITAL, 5_000_000_000);

        sqlx::query("UPDATE companies SET price_per_share=10000000 WHERE id=1")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(repository.ipo(1, "A", 10.0).await.unwrap(), 11_500_000);
        assert!(repository.ipo(1, "A", 20.0).await.is_err());
        assert_eq!(
            repository
                .reprice_listed(1, 1_000_000, 10_000_000)
                .await
                .unwrap(),
            Some((12_650_000, 10))
        );
    }

    #[tokio::test]
    async fn repricing_ignores_unlisted_and_missing_companies() {
        let repository = seeded_repository().await;
        assert_eq!(
            repository.reprice_listed(1, 1_000, 10_000).await.unwrap(),
            None
        );
        assert_eq!(
            repository.reprice_listed(999, 1_000, 10_000).await.unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn preferred_purchase_moves_wallet_money_into_company_cash() {
        let repository = seeded_repository().await;
        sqlx::query("INSERT INTO users(user_id,balance) VALUES(3,100000000)")
            .execute(&repository.pool)
            .await
            .unwrap();
        let cost = repository.buy_preferred(3, "A", 2, 100.0).await.unwrap();
        assert_eq!(cost, 40_000_000);
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT balance FROM users WHERE user_id=3")
                .fetch_one(&repository.pool)
                .await
                .unwrap(),
            60_000_000
        );
        assert_eq!(
            repository.company("A").await.unwrap().unwrap().cash,
            10_040_000_000
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT amount FROM transactions WHERE user_id=3 ORDER BY id DESC LIMIT 1"
            )
            .fetch_one(&repository.pool)
            .await
            .unwrap(),
            -40_000_000
        );
    }

    #[tokio::test]
    async fn esop_is_staff_only_and_capped() {
        let repository = seeded_repository().await;
        sqlx::query("INSERT INTO biz_staff(company_id,user_id,role) VALUES(1,9,'staff')")
            .execute(&repository.pool)
            .await
            .unwrap();
        assert!(repository.grant_esop(1, "A", 10, 1).await.is_err());
        assert_eq!(
            repository.company("A").await.unwrap().unwrap().total_shares,
            1_000
        );
        let new_total = repository.grant_esop(1, "A", 9, 100).await.unwrap();
        assert_eq!(new_total, 1_100);
        assert!(repository.grant_esop(1, "A", 9, 11).await.is_err());
        assert_eq!(
            repository.company("A").await.unwrap().unwrap().total_shares,
            1_100
        );
    }

    #[tokio::test]
    async fn loan_interest_and_repayment_preserve_the_lending_pool_ledger() {
        let repository = seeded_repository().await;
        sqlx::query("UPDATE companies SET cash=0 WHERE id=1")
            .execute(&repository.pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO users(user_id,balance) VALUES(1,10000000)")
            .execute(&repository.pool)
            .await
            .unwrap();
        repository
            .loan_company(1, "A", 1_000_000_000, 100.0)
            .await
            .unwrap();
        let initial_pool: i64 = sqlx::query_scalar("SELECT balance FROM biz_lend_pool WHERE id=1")
            .fetch_one(&repository.pool)
            .await
            .unwrap();
        assert_eq!(initial_pool, 499_000_000_000);
        assert_eq!(
            repository.company("A").await.unwrap().unwrap().cash,
            1_000_000_000
        );

        assert_eq!(
            repository.apply_debt_interest(1, 86_500.0).await.unwrap(),
            Some((1_500_000, 1_000_000_000))
        );
        assert_eq!(
            repository.debt("A").await.unwrap().unwrap().amount,
            1_500_000
        );
        assert_eq!(
            repository
                .repay_company(1, "A", 2_000_000, 86_600.0)
                .await
                .unwrap(),
            (1_500_000, 0)
        );
        assert_eq!(repository.debt("A").await.unwrap().unwrap().amount, 0);
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT balance FROM users WHERE user_id=1")
                .fetch_one(&repository.pool)
                .await
                .unwrap(),
            8_500_000
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT balance FROM biz_lend_pool WHERE id=1")
                .fetch_one(&repository.pool)
                .await
                .unwrap(),
            500_001_500_000
        );
    }

    #[tokio::test]
    async fn repaying_after_skipped_cycles_accrues_term_and_overdue_interest() {
        let repository = seeded_repository().await;
        sqlx::query("UPDATE companies SET cash=0 WHERE id=1")
            .execute(&repository.pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO users(user_id,balance) VALUES(1,2000000000)")
            .execute(&repository.pool)
            .await
            .unwrap();
        repository
            .loan_company(1, "A", 1_000_000_000, 100.0)
            .await
            .unwrap();
        sqlx::query("UPDATE companies SET cash=0 WHERE id=1")
            .execute(&repository.pool)
            .await
            .unwrap();

        let mut matured_balance = 1_000_000_000_i64;
        let mut days_left = 30_i64;
        for _ in 0..31 {
            let rate = if days_left > 0 { 15 } else { 20 };
            matured_balance += matured_balance * rate / 10_000;
            days_left = days_left.saturating_sub(1);
        }
        let (paid, remaining) = repository
            .repay_company(1, "A", 1_000_000_000, 31.0 * 86_400.0)
            .await
            .unwrap();
        assert_eq!(paid, 1_000_000_000);
        assert_eq!(remaining, matured_balance - paid);
        assert!(remaining > 0);
        assert_eq!(repository.debt("A").await.unwrap().unwrap().days_left, 0);
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT balance FROM users WHERE user_id=1")
                .fetch_one(&repository.pool)
                .await
                .unwrap(),
            1_000_000_000
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT balance FROM biz_lend_pool WHERE id=1")
                .fetch_one(&repository.pool)
                .await
                .unwrap(),
            500_000_000_000
        );
    }

    #[tokio::test]
    async fn failed_wallet_repayment_does_not_undo_elapsed_interest() {
        let repository = seeded_repository().await;
        sqlx::query("UPDATE companies SET cash=0 WHERE id=1")
            .execute(&repository.pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO users(user_id,balance) VALUES(1,0)")
            .execute(&repository.pool)
            .await
            .unwrap();
        repository
            .loan_company(1, "A", 1_000_000_000, 100.0)
            .await
            .unwrap();
        sqlx::query("UPDATE companies SET cash=0 WHERE id=1")
            .execute(&repository.pool)
            .await
            .unwrap();

        assert!(repository
            .repay_company(1, "A", 1_000_000_000, 5.0 * 86_400.0)
            .await
            .is_err());
        let debt = repository.debt("A").await.unwrap().unwrap();
        assert!(debt.amount > 1_000_000_000);
        assert_eq!(debt.days_left, 25);
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT last_accrued_day FROM biz_debt WHERE company_id=1"
            )
            .fetch_one(&repository.pool)
            .await
            .unwrap(),
            5
        );
    }

    #[tokio::test]
    async fn daily_business_run_accrues_term_and_overdue_interest_only_once() {
        let repository = seeded_repository().await;
        sqlx::query("UPDATE companies SET cash=0 WHERE id=1")
            .execute(&repository.pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO biz_debt(company_id,amount,daily_pay,days_left,last_accrued_day)
             VALUES(1,1000000000,0,30,1)",
        )
        .execute(&repository.pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO biz_lend_pool(id,balance) VALUES(1,500000000000)")
            .execute(&repository.pool)
            .await
            .unwrap();

        let first = repository
            .run_business_day(1, "A", 172_800.0)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(first.debt_interest, 1_500_000);
        assert!(first.debt_payment > 0);
        assert_eq!(first.remaining_debt, 1_001_500_000 - first.debt_payment);
        assert_eq!(first.cash, 0);
        assert_eq!(repository.debt("A").await.unwrap().unwrap().days_left, 29);
        assert_eq!(
            repository
                .run_business_day(1, "A", 172_801.0)
                .await
                .unwrap(),
            None
        );
        assert_eq!(
            repository.debt("A").await.unwrap().unwrap().amount,
            first.remaining_debt
        );

        sqlx::query("UPDATE biz_debt SET days_left=0 WHERE company_id=1")
            .execute(&repository.pool)
            .await
            .unwrap();
        let overdue = repository
            .run_business_day(1, "A", 259_200.0)
            .await
            .unwrap()
            .unwrap();
        let expected_overdue_interest = (i128::from(first.remaining_debt) * 20 / 10_000) as i64;
        assert_eq!(overdue.debt_interest, expected_overdue_interest);
        assert_eq!(
            overdue.remaining_debt,
            first.remaining_debt + expected_overdue_interest - overdue.debt_payment
        );
        assert_eq!(repository.debt("A").await.unwrap().unwrap().days_left, 0);
    }

    #[tokio::test]
    async fn failed_lending_pool_credit_rolls_back_daily_business_and_debt_updates() {
        let repository = seeded_repository().await;
        sqlx::query("UPDATE companies SET cash=0 WHERE id=1")
            .execute(&repository.pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO biz_debt(company_id,amount,daily_pay,days_left,last_accrued_day)
             VALUES(1,1000000000,0,30,1)",
        )
        .execute(&repository.pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO biz_lend_pool(id,balance) VALUES(1,9223372036854775806)")
            .execute(&repository.pool)
            .await
            .unwrap();

        assert!(repository
            .run_business_day(1, "A", 172_800.0)
            .await
            .is_err());
        assert_eq!(repository.company("A").await.unwrap().unwrap().cash, 0);
        assert_eq!(
            repository.debt("A").await.unwrap().unwrap().amount,
            1_000_000_000
        );
        let history_rows: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM biz_history WHERE company_id=1")
                .fetch_one(&repository.pool)
                .await
                .unwrap();
        assert_eq!(history_rows, 0);
    }

    #[tokio::test]
    async fn bid_cancellation_refunds_once_from_escrow() {
        let repository = seeded_repository().await;
        sqlx::query("INSERT INTO users(user_id,balance) VALUES(8,20000000000)")
            .execute(&repository.pool)
            .await
            .unwrap();
        repository
            .place_bid(8, "A", 11_000_000_000, 100.0)
            .await
            .unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT balance FROM users WHERE user_id=8")
                .fetch_one(&repository.pool)
                .await
                .unwrap(),
            9_000_000_000
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT balance FROM biz_lend_pool WHERE id=1")
                .fetch_one(&repository.pool)
                .await
                .unwrap(),
            511_000_000_000
        );
        assert_eq!(
            repository.cancel_latest_bid(8, 200.0).await.unwrap(),
            ("A".to_string(), 11_000_000_000)
        );
        assert!(repository.cancel_latest_bid(8, 300.0).await.is_err());
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT balance FROM users WHERE user_id=8")
                .fetch_one(&repository.pool)
                .await
                .unwrap(),
            20_000_000_000
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT balance FROM biz_lend_pool WHERE id=1")
                .fetch_one(&repository.pool)
                .await
                .unwrap(),
            500_000_000_000
        );
    }

    #[tokio::test]
    async fn takeover_requires_buyer_chair_and_pays_selling_shareholders() {
        let repository = seeded_repository().await;
        sqlx::query("INSERT INTO shares(user_id,company_id,amount) VALUES(2,2,600),(3,2,400)")
            .execute(&repository.pool)
            .await
            .unwrap();
        assert!(repository.takeover(2, "A", "B", 510, 100.0).await.is_err());
        sqlx::query("INSERT INTO users(user_id,balance) VALUES(2,0)")
            .execute(&repository.pool)
            .await
            .unwrap();
        let (cost, ratio, acquired) = repository.takeover(1, "A", "B", 510, 100.0).await.unwrap();
        assert_eq!(cost, 5_100_000_000);
        assert_eq!(ratio, 0.51);
        assert!(acquired);
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT balance FROM users WHERE user_id=2")
                .fetch_one(&repository.pool)
                .await
                .unwrap(),
            5_100_000_000
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT owner_id FROM companies WHERE id=2")
                .fetch_one(&repository.pool)
                .await
                .unwrap(),
            1
        );
    }

    #[tokio::test]
    async fn profit_day_breaks_bankruptcy_streak_and_liquidation_is_guarded() {
        let repository = seeded_repository().await;
        sqlx::query("INSERT INTO biz_meta(company_id,last_tick) VALUES(1,10)")
            .execute(&repository.pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO biz_history(company_id,day,revenue,cost,profit,tax)
             VALUES(1,10,0,10,-10,0),(1,11,10,0,10,0),(1,12,0,10,-10,0)",
        )
        .execute(&repository.pool)
        .await
        .unwrap();
        let status = repository.bankruptcy_status("A").await.unwrap();
        assert_eq!(status.loss_streak, 1);
        assert!(!status.bankrupt);
        assert!(repository.bankrupt("A").await.is_err());

        sqlx::query(
            "INSERT INTO biz_history(company_id,day,revenue,cost,profit,tax)
             VALUES(1,13,0,10,-10,0),(1,14,0,10,-10,0)",
        )
        .execute(&repository.pool)
        .await
        .unwrap();
        let status = repository.bankruptcy_status("A").await.unwrap();
        assert!(status.bankrupt);
        assert_eq!(repository.bankrupt("A").await.unwrap(), 0);
        assert!(repository.company("A").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn financial_report_aggregates_history_debt_and_active_payroll() {
        let repository = seeded_repository().await;
        sqlx::query(
            "INSERT INTO biz_history(company_id,day,revenue,cost,profit,tax)
             VALUES(1,4,100,60,40,5),(1,3,200,100,100,10)",
        )
        .execute(&repository.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO biz_debt(company_id,amount,daily_pay,days_left) VALUES(1,500,0,12)",
        )
        .execute(&repository.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO biz_staff(company_id,user_id,role,salary,active)
             VALUES(1,7,'staff',25,1),(1,8,'staff',100,0)",
        )
        .execute(&repository.pool)
        .await
        .unwrap();

        let report = repository
            .financial_report("A", 7, 10.0 * 86_400.0)
            .await
            .unwrap();
        assert_eq!(report.runs, 1);
        assert_eq!(report.revenue, 100);
        assert_eq!(report.cost, 60);
        assert_eq!(report.profit, 40);
        assert_eq!(report.tax, 5);
        assert_eq!(report.debt, 500);
        assert_eq!(report.days_left, 12);
        assert_eq!(report.payroll, 25);
    }

    #[tokio::test]
    async fn daily_business_run_pays_staff_taxes_and_reprices_listed_shares_once() {
        let repository = seeded_repository().await;
        sqlx::query("INSERT INTO biz_meta(company_id,industry,listed) VALUES(1,'dichvu',1)")
            .execute(&repository.pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO biz_listing(company_id,listed_at,price,change_pct)
             VALUES(1,0,10000000,0)",
        )
        .execute(&repository.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO biz_staff(company_id,user_id,role,salary,active)
             VALUES(1,9,'nhanvien',100000,1)",
        )
        .execute(&repository.pool)
        .await
        .unwrap();

        let now = 10.0 * 86_400.0 + 100.0;
        let report = repository
            .run_business_day(1, "A", now)
            .await
            .unwrap()
            .expect("daily cycle should run");
        assert!(report.revenue > 0);
        assert_eq!(report.payroll, 100_000);
        assert!(report.tax > 0);
        assert!(report.profit > 0);
        assert!(report.price_change.is_some());
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT balance FROM users WHERE user_id=9")
                .fetch_one(&repository.pool)
                .await
                .unwrap(),
            100_000
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM biz_history WHERE company_id=1 AND day=10"
            )
            .fetch_one(&repository.pool)
            .await
            .unwrap(),
            1
        );
        assert!(repository
            .run_business_day(1, "A", now + 60.0)
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn daily_business_run_checks_ceo_access_and_applies_active_contract_boost() {
        let repository = seeded_repository().await;
        let now = 20.0 * 86_400.0 + 1_000.0;
        assert!(repository.run_business_day(2, "A", now).await.is_err());
        sqlx::query(
            "INSERT INTO biz_staff(company_id,user_id,role,salary,active)
             VALUES(1,2,'ceo',0,1)",
        )
        .execute(&repository.pool)
        .await
        .unwrap();
        let base = repository
            .run_business_day(2, "A", now)
            .await
            .unwrap()
            .unwrap();
        sqlx::query(
            "INSERT INTO biz_contract(company_id,kind,until,cost)
             VALUES(1,'marketing',?,0)",
        )
        .bind(now + 86_400.0)
        .execute(&repository.pool)
        .await
        .unwrap();
        sqlx::query("UPDATE biz_meta SET last_tick=? WHERE company_id=1")
            .bind(now - 2.0 * 86_400.0)
            .execute(&repository.pool)
            .await
            .unwrap();
        let boosted = repository
            .run_business_day(2, "A", now)
            .await
            .unwrap()
            .unwrap();
        assert!(boosted.revenue > base.revenue);
    }

    #[tokio::test]
    async fn concurrent_daily_business_runs_commit_only_once() {
        let repository = seeded_repository().await;
        let now = 30.0 * 86_400.0;
        let (first, second, third) = tokio::join!(
            repository.run_business_day(1, "A", now),
            repository.run_business_day(1, "A", now),
            repository.run_business_day(1, "A", now)
        );
        let results = [first, second, third];
        assert!(results.iter().all(Result::is_ok));
        assert_eq!(
            results
                .iter()
                .filter(|result| matches!(result, Ok(Some(_))))
                .count(),
            1
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM biz_history WHERE company_id=1 AND day=30"
            )
            .fetch_one(&repository.pool)
            .await
            .unwrap(),
            1
        );
    }
}
