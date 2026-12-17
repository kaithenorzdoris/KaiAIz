//! Khôi phục database an toàn theo hai bước, áp dụng khi khởi động lại.
//!
//! Bước 1 (lệnh `restore`): kiểm tra tên file, SHA-256, `PRAGMA integrity_check`, yêu cầu mã xác nhận,
//! tạo bản sao lưu an toàn của DB hiện tại rồi "dàn dựng" file khôi phục.
//! Bước 2 (khi khởi động, trước khi mở pool): thay file nguyên tử và giữ lại bản cũ.
//! Không bao giờ ghi đè DB đang mở, nên không thể làm hỏng dữ liệu đang chạy.

use anyhow::{anyhow, bail, Context, Result};
use sha2::{Digest, Sha256};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const PENDING_FILE: &str = "restore_pending.sqlite3";
const ALLOWED_SUFFIXES: [&str; 3] = [".sqlite3.bak", ".sqlite3", ".db"];

/// Chỉ nhận tên file đơn giản nằm trong thư mục backup (chống path traversal).
pub fn resolve_backup(backup_dir: &Path, name: &str) -> Result<PathBuf> {
    let name = name.trim();
    let valid_chars = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if name.is_empty() || name.len() > 128 || !valid_chars || name.contains("..") {
        bail!("Tên file sao lưu không hợp lệ.");
    }
    if !ALLOWED_SUFFIXES.iter().any(|suffix| name.ends_with(suffix)) {
        bail!("File sao lưu phải có đuôi .sqlite3.bak, .sqlite3 hoặc .db.");
    }
    let candidate = backup_dir.join(name);
    let canonical_dir = backup_dir
        .canonicalize()
        .with_context(|| "Thư mục sao lưu chưa tồn tại.")?;
    let canonical = candidate
        .canonicalize()
        .map_err(|_| anyhow!("Không tìm thấy file sao lưu `{name}`."))?;
    if !canonical.starts_with(&canonical_dir) || !canonical.is_file() {
        bail!("File sao lưu nằm ngoài thư mục cho phép.");
    }
    Ok(canonical)
}

pub fn confirmation_code(sha256: &str) -> String {
    format!(
        "XACNHAN-{}",
        sha256.chars().take(8).collect::<String>().to_uppercase()
    )
}

pub fn file_sha256(path: &Path) -> Result<(String, u64)> {
    let bytes = fs::read(path)?;
    Ok((format!("{:x}", Sha256::digest(&bytes)), bytes.len() as u64))
}

/// Mở file ở chế độ chỉ đọc và chạy `PRAGMA integrity_check`.
pub async fn integrity_ok(path: &Path) -> Result<bool> {
    let options = SqliteConnectOptions::new().filename(path).read_only(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(|_| anyhow!("Không mở được file sao lưu (có thể bị hỏng)."))?;
    let result: Result<String, sqlx::Error> = sqlx::query_scalar("PRAGMA integrity_check;")
        .fetch_one(&pool)
        .await;
    pool.close().await;
    Ok(result
        .map_err(|_| anyhow!("Không kiểm tra được tính toàn vẹn của file sao lưu."))?
        .trim()
        .eq_ignore_ascii_case("ok"))
}

/// Sao chép vào `restore_pending.sqlite3` (ghi file tạm rồi đổi tên nên không bao giờ dang dở).
pub fn stage_restore(data_dir: &Path, backup: &Path) -> Result<PathBuf> {
    fs::create_dir_all(data_dir)?;
    let tmp = data_dir.join(format!("{PENDING_FILE}.tmp"));
    let pending = data_dir.join(PENDING_FILE);
    fs::copy(backup, &tmp)?;
    fs::rename(&tmp, &pending)?;
    Ok(pending)
}

/// Gọi khi khởi động, TRƯỚC khi mở pool. Trả về đường dẫn bản DB cũ đã được giữ lại.
pub fn apply_pending_restore(data_dir: &Path, db_path: &Path) -> Result<Option<PathBuf>> {
    let pending = data_dir.join(PENDING_FILE);
    if !pending.exists() {
        return Ok(None);
    }
    let keep_dir = data_dir.join("backups");
    fs::create_dir_all(&keep_dir)?;
    let stamp = chrono::Utc::now().format("%Y%m%d_%H%M%S");
    let kept = keep_dir.join(format!("pre_restore.{stamp}.sqlite3.old"));
    if db_path.exists() {
        fs::rename(db_path, &kept)?;
    }
    for ext in ["-wal", "-shm"] {
        let sidecar = PathBuf::from(format!("{}{ext}", db_path.display()));
        if sidecar.exists() {
            let _ = fs::remove_file(sidecar);
        }
    }
    if let Err(error) = fs::rename(&pending, db_path) {
        // Hoàn tác: trả DB cũ về chỗ cũ để bot vẫn chạy được.
        if kept.exists() {
            let _ = fs::rename(&kept, db_path);
        }
        return Err(anyhow!("Không áp dụng được bản khôi phục: {error}"));
    }
    Ok(Some(kept))
}

/// Liệt kê tối đa `limit` bản sao lưu mới nhất (tên, dung lượng).
pub fn list_backups(backup_dir: &Path, limit: usize) -> Vec<(String, u64)> {
    let Ok(entries) = fs::read_dir(backup_dir) else {
        return Vec::new();
    };
    let mut files: Vec<(String, u64)> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let size = e.metadata().ok()?.len();
            ALLOWED_SUFFIXES
                .iter()
                .any(|s| name.ends_with(s))
                .then_some((name, size))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files.truncate(limit);
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "kai_restore_{tag}_{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn resolve_backup_rejects_traversal_and_bad_names() {
        let dir = temp_dir("resolve");
        fs::write(dir.join("kai.1.sqlite3.bak"), b"x").unwrap();
        for bad in [
            "",
            "../etc/passwd",
            "..",
            "a/b.sqlite3.bak",
            "a\\b.db",
            "kai.txt",
            "ké.db",
            &"a".repeat(200),
        ] {
            assert!(resolve_backup(&dir, bad).is_err(), "phải từ chối: {bad:?}");
        }
        assert!(resolve_backup(&dir, "missing.sqlite3.bak").is_err());
        assert!(resolve_backup(&dir, "kai.1.sqlite3.bak").is_ok());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn confirmation_code_is_derived_from_sha() {
        assert_eq!(confirmation_code("abcdef0123456789"), "XACNHAN-ABCDEF01");
    }

    #[tokio::test]
    async fn integrity_check_accepts_real_db_and_rejects_garbage() {
        let dir = temp_dir("integrity");
        let good = dir.join("good.sqlite3");
        let pool = kai_database::open_sqlite_db(good.to_string_lossy())
            .await
            .unwrap();
        sqlx::query("CREATE TABLE t(x INTEGER)")
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
        assert!(integrity_ok(&good).await.unwrap());
        let bad = dir.join("bad.sqlite3");
        fs::write(&bad, b"this is not a sqlite database at all").unwrap();
        assert!(integrity_ok(&bad).await.is_err() || !integrity_ok(&bad).await.unwrap());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn stage_then_apply_swaps_database_and_keeps_the_old_one() {
        let data = temp_dir("swap");
        let db = data.join("kai.sqlite3");
        fs::write(&db, b"OLD").unwrap();
        fs::write(PathBuf::from(format!("{}-wal", db.display())), b"wal").unwrap();
        let backup = data.join("src.sqlite3.bak");
        fs::write(&backup, b"NEW").unwrap();

        assert!(
            apply_pending_restore(&data, &db).unwrap().is_none(),
            "không có gì để áp dụng"
        );
        stage_restore(&data, &backup).unwrap();
        let kept = apply_pending_restore(&data, &db).unwrap().unwrap();
        assert_eq!(fs::read(&db).unwrap(), b"NEW");
        assert_eq!(fs::read(&kept).unwrap(), b"OLD", "DB cũ phải được giữ lại");
        assert!(!data.join(PENDING_FILE).exists());
        assert!(!PathBuf::from(format!("{}-wal", db.display())).exists());
        let _ = fs::remove_dir_all(data);
    }

    #[test]
    fn list_backups_is_newest_first_and_limited() {
        let dir = temp_dir("list");
        for n in [
            "kai.1.sqlite3.bak",
            "kai.2.sqlite3.bak",
            "kai.3.sqlite3.bak",
            "note.txt",
        ] {
            fs::write(dir.join(n), b"x").unwrap();
        }
        let listed = list_backups(&dir, 2);
        assert_eq!(
            listed.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(),
            vec!["kai.3.sqlite3.bak", "kai.2.sqlite3.bak"]
        );
        let _ = fs::remove_dir_all(dir);
    }
}
