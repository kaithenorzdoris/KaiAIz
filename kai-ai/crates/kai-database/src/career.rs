use crate::repositories::AtomicBalanceRepository;
use anyhow::{anyhow, Result};
use chrono::Utc;
use sqlx::{FromRow, SqlitePool};

pub const DEGREE_CATALOG: &[(&str, &str, i64, i64)] = &[
    ("highschool", "Bằng Tốt Nghiệp Phổ Thông", 0, 0),
    ("bachelor", "Bằng Cử Nhân Đại Học", 20_000_000, 300), // 300s study for bot simulation
    ("master", "Bằng Thạc Sĩ", 50_000_000, 600),
    ("doctor", "Bằng Tiến Sĩ", 120_000_000, 1200),
];

pub const JOB_CATALOG: &[(&str, &str, &str, i64, i64)] = &[
    ("intern", "Thực Tập Sinh", "highschool", 5_000_000, 0),
    ("junior", "Chuyên Viên Sơ Cấp", "highschool", 12_000_000, 3),
    ("specialist", "Chuyên Viên Chính", "bachelor", 25_000_000, 8),
    ("senior", "Chuyên Gia Cao Cấp", "bachelor", 45_000_000, 15),
    ("lead", "Trưởng Nhóm Kỹ Thuật", "master", 80_000_000, 25),
    ("manager", "Giám Đốc Bộ Phận", "master", 150_000_000, 40),
    (
        "director",
        "Tổng Giám Đốc (C-Level)",
        "doctor",
        300_000_000,
        60,
    ),
];

#[derive(Debug, Clone, FromRow, PartialEq)]
pub struct EducationRow {
    pub user_id: i64,
    pub degree: String,
    pub enrolled_degree: Option<String>,
    pub enrolled_at: Option<f64>,
    pub tuition_paid: i64,
}

#[derive(Debug, Clone, FromRow, PartialEq)]
pub struct CareerRow {
    pub user_id: i64,
    pub job_id: String,
    pub job_title: String,
    pub salary: i64,
    pub reputation: i64,
    pub work_count: i64,
    pub last_worked: f64,
}

#[derive(Debug, Clone)]
pub struct SchoolStatus {
    pub current_degree: String,
    pub current_degree_title: String,
    pub enrolled_degree: Option<String>,
    pub enrolled_degree_title: Option<String>,
    pub study_remaining_secs: i64,
    pub is_graduated_ready: bool,
}

#[derive(Debug, Clone)]
pub struct CareerProfile {
    pub degree_title: String,
    pub job_title: String,
    pub salary: i64,
    pub reputation: i64,
    pub work_count: i64,
    pub next_job_title: Option<String>,
    pub next_job_work_needed: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct CareerRepository {
    pool: SqlitePool,
}

impl CareerRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn ensure_schema(&self) -> Result<()> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS user_education (
                user_id INTEGER PRIMARY KEY,
                degree TEXT NOT NULL DEFAULT 'highschool',
                enrolled_degree TEXT,
                enrolled_at REAL,
                tuition_paid INTEGER NOT NULL DEFAULT 0
            );",
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            "CREATE TABLE IF NOT EXISTS user_career (
                user_id INTEGER PRIMARY KEY,
                job_id TEXT NOT NULL DEFAULT 'intern',
                job_title TEXT NOT NULL DEFAULT 'Thực Tập Sinh',
                salary INTEGER NOT NULL DEFAULT 5000000,
                reputation INTEGER NOT NULL DEFAULT 10,
                work_count INTEGER NOT NULL DEFAULT 0,
                last_worked REAL NOT NULL DEFAULT 0
            );",
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    pub async fn get_education(&self, user_id: i64) -> Result<EducationRow> {
        let row = sqlx::query_as::<_, EducationRow>(
            "SELECT user_id, degree, enrolled_degree, enrolled_at, tuition_paid
             FROM user_education WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;

        if let Some(edu) = row {
            Ok(edu)
        } else {
            sqlx::query("INSERT OR IGNORE INTO user_education (user_id) VALUES (?)")
                .bind(user_id)
                .execute(&self.pool)
                .await?;
            Ok(EducationRow {
                user_id,
                degree: "highschool".to_string(),
                enrolled_degree: None,
                enrolled_at: None,
                tuition_paid: 0,
            })
        }
    }

    pub async fn get_career(&self, user_id: i64) -> Result<CareerRow> {
        let row = sqlx::query_as::<_, CareerRow>(
            "SELECT user_id, job_id, job_title, salary, reputation, work_count, last_worked
             FROM user_career WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;

        if let Some(career) = row {
            Ok(career)
        } else {
            sqlx::query("INSERT OR IGNORE INTO user_career (user_id) VALUES (?)")
                .bind(user_id)
                .execute(&self.pool)
                .await?;
            Ok(CareerRow {
                user_id,
                job_id: "intern".to_string(),
                job_title: "Thực Tập Sinh".to_string(),
                salary: 5_000_000,
                reputation: 10,
                work_count: 0,
                last_worked: 0.0,
            })
        }
    }

    pub async fn get_school_status(&self, user_id: i64) -> Result<SchoolStatus> {
        self.ensure_schema().await?;
        let edu = self.get_education(user_id).await?;
        let now_sec = Utc::now().timestamp() as f64;

        let current_degree_title = DEGREE_CATALOG
            .iter()
            .find(|(k, _, _, _)| *k == edu.degree)
            .map(|(_, title, _, _)| title.to_string())
            .unwrap_or_else(|| "Phổ Thông".to_string());

        let mut enrolled_degree_title = None;
        let mut study_remaining_secs = 0;
        let mut is_graduated_ready = false;

        if let (Some(ref enrolled), Some(enrolled_at)) =
            (edu.enrolled_degree.as_ref(), edu.enrolled_at)
        {
            if let Some((_, title, _, duration)) =
                DEGREE_CATALOG.iter().find(|(k, _, _, _)| k == enrolled)
            {
                enrolled_degree_title = Some(title.to_string());
                let elapsed = (now_sec - enrolled_at) as i64;
                if elapsed >= *duration {
                    is_graduated_ready = true;
                    study_remaining_secs = 0;
                } else {
                    study_remaining_secs = duration - elapsed;
                }
            }
        }

        Ok(SchoolStatus {
            current_degree: edu.degree,
            current_degree_title,
            enrolled_degree: edu.enrolled_degree,
            enrolled_degree_title,
            study_remaining_secs,
            is_graduated_ready,
        })
    }

    pub async fn enroll(&self, user_id: i64, degree_key: &str) -> Result<(String, i64, i64)> {
        self.ensure_schema().await?;
        let target = DEGREE_CATALOG
            .iter()
            .find(|(k, _, _, _)| k.eq_ignore_ascii_case(degree_key))
            .ok_or_else(|| {
                anyhow!("Bậc học không hợp lệ. Các bậc học: bachelor, master, doctor.")
            })?;

        let (target_key, target_title, tuition, _duration) = *target;
        if target_key == "highschool" {
            return Err(anyhow!("Bạn đã có bằng phổ thông mặc định."));
        }

        let edu = self.get_education(user_id).await?;
        if edu.degree == target_key {
            return Err(anyhow!("Bạn đã tốt nghiệp bậc học **{target_title}** rồi!"));
        }
        if edu.enrolled_degree.is_some() {
            return Err(anyhow!(
                "Bạn đang trong khóa học. Hãy hoàn tất hoặc tốt nghiệp trước."
            ));
        }

        // Check prerequisite
        match target_key {
            "master" if edu.degree != "bachelor" => {
                return Err(anyhow!(
                    "Bạn cần có Bằng Cử Nhân trước khi đăng ký Thạc Sĩ!"
                ));
            }
            "doctor" if edu.degree != "master" => {
                return Err(anyhow!(
                    "Bạn cần có Bằng Thạc Sĩ trước khi đăng ký Tiến Sĩ!"
                ));
            }
            _ => {}
        }

        let now_sec = Utc::now().timestamp() as f64;
        let mut tx = self.pool.begin().await?;

        // Debit wallet
        let current_balance: i64 =
            sqlx::query_scalar("SELECT balance FROM users WHERE user_id = ?")
                .bind(user_id)
                .fetch_one(&mut *tx)
                .await?;

        if current_balance < tuition {
            tx.rollback().await?;
            return Err(anyhow!(
                "Ví không đủ tiền đóng học phí: cần {tuition} VNĐ, hiện có {current_balance} VNĐ."
            ));
        }

        let (new_balance, _) = AtomicBalanceRepository::apply_delta(
            &mut tx,
            user_id,
            -tuition,
            "career_enroll",
            "Học phí nghề nghiệp",
            Some(&format!("career-enroll-{user_id}-{degree_key}-{now_sec}")),
        )
        .await?;

        sqlx::query(
            "UPDATE user_education
             SET enrolled_degree = ?, enrolled_at = ?, tuition_paid = ?
             WHERE user_id = ?",
        )
        .bind(target_key)
        .bind(now_sec)
        .bind(tuition)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            "INSERT INTO transactions (user_id, kind, amount, balance_after, created_at, note)
             VALUES (?, 'tuition', ?, ?, ?, ?)",
        )
        .bind(user_id)
        .bind(-tuition)
        .bind(new_balance)
        .bind(now_sec)
        .bind(format!("Học phí: {target_title}"))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok((target_title.to_string(), tuition, new_balance))
    }

    pub async fn graduate(&self, user_id: i64) -> Result<String> {
        self.ensure_schema().await?;
        let edu = self.get_education(user_id).await?;

        let Some(enrolled) = edu.enrolled_degree else {
            return Err(anyhow!(
                "Bạn chưa đăng ký khóa học nào. Dùng `!enroll <degree>` để nhập học."
            ));
        };
        let Some(enrolled_at) = edu.enrolled_at else {
            return Err(anyhow!("Không tìm thấy thời gian nhập học hợp lệ."));
        };

        let target = DEGREE_CATALOG
            .iter()
            .find(|(k, _, _, _)| *k == enrolled)
            .ok_or_else(|| anyhow!("Khóa học không hợp lệ."))?;

        let (_, title, _, duration) = *target;
        let now_sec = Utc::now().timestamp() as f64;
        let elapsed = (now_sec - enrolled_at) as i64;

        if elapsed < duration {
            let left = duration - elapsed;
            return Err(anyhow!(
                "Bạn chưa đủ thời gian tốt nghiệp! Cần học thêm **{left} giây** nữa."
            ));
        }

        let mut tx = self.pool.begin().await?;

        sqlx::query(
            "UPDATE user_education
             SET degree = ?, enrolled_degree = NULL, enrolled_at = NULL, tuition_paid = 0
             WHERE user_id = ?",
        )
        .bind(enrolled)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

        // Bonus reputation upon graduation
        sqlx::query("UPDATE user_career SET reputation = reputation + 25 WHERE user_id = ?")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;

        tx.commit().await?;

        Ok(title.to_string())
    }

    pub async fn apply_job(&self, user_id: i64, job_id: &str) -> Result<(String, i64)> {
        self.ensure_schema().await?;
        let job = JOB_CATALOG
            .iter()
            .find(|(k, _, _, _, _)| k.eq_ignore_ascii_case(job_id))
            .ok_or_else(|| {
                anyhow!("Vị trí công việc không tồn tại. Xem danh sách bằng `!vieclam`.")
            })?;

        let (target_id, title, req_degree, salary, req_exp) = *job;
        let edu = self.get_education(user_id).await?;
        let career = self.get_career(user_id).await?;

        // Check degree ranking
        let rank = |d: &str| match d {
            "doctor" => 3,
            "master" => 2,
            "bachelor" => 1,
            _ => 0,
        };

        if rank(&edu.degree) < rank(req_degree) {
            let req_title = DEGREE_CATALOG
                .iter()
                .find(|(k, _, _, _)| *k == req_degree)
                .map(|(_, t, _, _)| *t)
                .unwrap_or(req_degree);
            return Err(anyhow!(
                "Vị trí **{title}** yêu cầu tối thiểu **{req_title}**!"
            ));
        }

        if career.work_count < req_exp {
            return Err(anyhow!(
                "Vị trí **{title}** yêu cầu ít nhất **{req_exp}** ca làm việc (bạn có: {} ca).",
                career.work_count
            ));
        }

        sqlx::query(
            "UPDATE user_career SET job_id = ?, job_title = ?, salary = ? WHERE user_id = ?",
        )
        .bind(target_id)
        .bind(title)
        .bind(salary)
        .bind(user_id)
        .execute(&self.pool)
        .await?;

        Ok((title.to_string(), salary))
    }

    pub async fn promote(&self, user_id: i64) -> Result<(String, i64)> {
        self.ensure_schema().await?;
        let career = self.get_career(user_id).await?;
        let edu = self.get_education(user_id).await?;

        let current_idx = JOB_CATALOG
            .iter()
            .position(|(k, _, _, _, _)| *k == career.job_id)
            .ok_or_else(|| anyhow!("Không tìm thấy thông tin công việc hiện tại."))?;

        if current_idx + 1 >= JOB_CATALOG.len() {
            return Err(anyhow!(
                "Bạn đã đạt vị trí cao nhất trong sự nghiệp (**{}**)!",
                career.job_title
            ));
        }

        let next_job = JOB_CATALOG[current_idx + 1];
        let (next_id, next_title, req_degree, next_salary, req_exp) = next_job;

        let rank = |d: &str| match d {
            "doctor" => 3,
            "master" => 2,
            "bachelor" => 1,
            _ => 0,
        };

        if rank(&edu.degree) < rank(req_degree) {
            return Err(anyhow!(
                "Để thăng chức lên **{next_title}**, bạn cần học thêm bằng **{req_degree}**!"
            ));
        }

        if career.work_count < req_exp {
            return Err(anyhow!(
                "Bạn cần làm việc thêm **{} ca** để đủ điều kiện thăng chức!",
                req_exp - career.work_count
            ));
        }

        sqlx::query(
            "UPDATE user_career SET job_id = ?, job_title = ?, salary = ?, reputation = reputation + 10 WHERE user_id = ?",
        )
        .bind(next_id)
        .bind(next_title)
        .bind(next_salary)
        .bind(user_id)
        .execute(&self.pool)
        .await?;

        Ok((next_title.to_string(), next_salary))
    }

    pub async fn work_shift(&self, user_id: i64) -> Result<(String, i64, i64, i64)> {
        self.ensure_schema().await?;
        let career = self.get_career(user_id).await?;
        if career.job_id == "unemployed" || career.salary <= 0 {
            return Err(anyhow!(
                "Bạn đang thất nghiệp. Dùng `!vieclam` và `!ungtuyen <mã nghề>` trước nhé!"
            ));
        }
        let mut tx = self.pool.begin().await?;
        sqlx::query("INSERT OR IGNORE INTO users(user_id, balance, bank) VALUES(?, 0, 0)")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        let now = Utc::now().timestamp();
        let (new_bal, _) = AtomicBalanceRepository::apply_delta(
            &mut tx,
            user_id,
            career.salary,
            "career_work",
            &career.job_title,
            Some(&format!("career-work-{user_id}-{now}")),
        )
        .await?;
        sqlx::query("UPDATE user_career SET work_count = work_count + 1, reputation = reputation + 1 WHERE user_id = ?")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok((
            career.job_title,
            career.salary,
            career.work_count + 1,
            new_bal,
        ))
    }

    pub async fn resign(&self, user_id: i64) -> Result<()> {
        self.ensure_schema().await?;
        sqlx::query(
            "UPDATE user_career SET job_id = 'unemployed', job_title = 'Thất Nghiệp', salary = 0 WHERE user_id = ?",
        )
        .bind(user_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn get_profile(&self, user_id: i64) -> Result<CareerProfile> {
        self.ensure_schema().await?;
        let edu = self.get_education(user_id).await?;
        let career = self.get_career(user_id).await?;

        let degree_title = DEGREE_CATALOG
            .iter()
            .find(|(k, _, _, _)| *k == edu.degree)
            .map(|(_, t, _, _)| t.to_string())
            .unwrap_or_else(|| "Phổ Thông".to_string());

        let current_idx = JOB_CATALOG
            .iter()
            .position(|(k, _, _, _, _)| *k == career.job_id);

        let (next_job_title, next_job_work_needed) = if let Some(idx) = current_idx {
            if idx + 1 < JOB_CATALOG.len() {
                let next = JOB_CATALOG[idx + 1];
                let needed = (next.4 - career.work_count).max(0);
                (Some(next.1.to_string()), Some(needed))
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };

        Ok(CareerProfile {
            degree_title,
            job_title: career.job_title,
            salary: career.salary,
            reputation: career.reputation,
            work_count: career.work_count,
            next_job_title,
            next_job_work_needed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_sqlite_db;

    #[tokio::test]
    async fn school_enroll_and_graduation_flow() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repo = CareerRepository::new(pool.clone());
        repo.ensure_schema().await.unwrap();

        // Ensure user has funds
        sqlx::query(
            "CREATE TABLE users (user_id INTEGER PRIMARY KEY, balance INTEGER, bank INTEGER);",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("CREATE TABLE transactions (id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER, kind TEXT, amount INTEGER, balance_after INTEGER, created_at REAL, note TEXT);")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO users (user_id, balance, bank) VALUES (101, 30000000, 0)")
            .execute(&pool)
            .await
            .unwrap();

        // 1. Enroll bachelor
        let (title, cost, balance_after) = repo.enroll(101, "bachelor").await.unwrap();
        assert_eq!(cost, 20_000_000);
        assert_eq!(balance_after, 10_000_000);
        assert!(title.contains("Cử Nhân"));

        // Premature graduation should fail
        let grad_err = repo.graduate(101).await;
        assert!(grad_err.is_err());

        // Fast forward enrolled_at
        sqlx::query(
            "UPDATE user_education SET enrolled_at = enrolled_at - 400 WHERE user_id = 101",
        )
        .execute(&pool)
        .await
        .unwrap();

        let grad = repo.graduate(101).await.unwrap();
        assert!(grad.contains("Cử Nhân"));

        let status = repo.get_school_status(101).await.unwrap();
        assert_eq!(status.current_degree, "bachelor");
    }

    #[tokio::test]
    async fn career_apply_and_promotion_checks() {
        let pool = open_sqlite_db("sqlite::memory:").await.unwrap();
        let repo = CareerRepository::new(pool);
        repo.ensure_schema().await.unwrap();

        // User starts with highschool
        let (title, salary) = repo.apply_job(202, "intern").await.unwrap();
        assert_eq!(title, "Thực Tập Sinh");
        assert_eq!(salary, 5_000_000);

        // Applying for specialist without bachelor should fail
        let apply_fail = repo.apply_job(202, "specialist").await;
        assert!(apply_fail.is_err());
    }
}
