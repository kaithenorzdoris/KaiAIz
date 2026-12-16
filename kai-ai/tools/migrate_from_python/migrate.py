#!/usr/bin/env python3
"""
One-way migration from KaiAI's legacy economy.db to the Rust SQLite schema.
The source database is opened read-only. Use --dry-run first.
"""

import argparse
import json
import sqlite3
from pathlib import Path


def read_only_uri(path: Path) -> str:
    return f"file:{path.resolve().as_posix()}?mode=ro"


def table_columns(connection: sqlite3.Connection, table: str):
    try:
        return {row[1] for row in connection.execute(f"PRAGMA table_info({table})")}
    except sqlite3.Error:
        return set()


def migrate(source: Path, target: Path, dry_run: bool) -> dict:
    source_conn = sqlite3.connect(read_only_uri(source), uri=True)
    source_conn.row_factory = sqlite3.Row

    target_conn = sqlite3.connect(":memory:" if dry_run else target)
    target_conn.execute("PRAGMA foreign_keys=ON")
    target_conn.execute(
        "CREATE TABLE IF NOT EXISTS users ("
        "user_id INTEGER PRIMARY KEY,"
        "balance INTEGER NOT NULL DEFAULT 0 CHECK (balance >= 0),"
        "bank INTEGER NOT NULL DEFAULT 0 CHECK (bank >= 0)"
        ")"
    )
    # Correct SQLite declarations in case the target schema was created with an
    # older draft; the migration never writes negative balances.
    target_conn.execute(
        "CREATE TABLE IF NOT EXISTS transactions("
        "id INTEGER PRIMARY KEY AUTOINCREMENT,"
        "user_id INTEGER NOT NULL,"
        "kind TEXT NOT NULL,"
        "amount INTEGER NOT NULL,"
        "balance_after INTEGER NOT NULL,"
        "created_at REAL NOT NULL,"
        "note TEXT DEFAULT '',"
        "idempotency_key TEXT)"
    )

    source_tables = {
        row[0]
        for row in source_conn.execute(
            "SELECT name FROM sqlite_master WHERE type='table'"
        )
    }
    report = {
        "source": str(source),
        "target": str(target),
        "dry_run": dry_run,
        "tables": {},
    }

    if "users" in source_tables:
        columns = table_columns(source_conn, "users")
        user_id_col = "user_id" if "user_id" in columns else "id"
        balance_col = "balance" if "balance" in columns else "wallet"
        bank_col = "bank" if "bank" in columns else "bank"
        if user_id_col in columns:
            rows = list(
                source_conn.execute(
                    f'SELECT "{user_id_col}" AS uid, '
                    f'COALESCE("{balance_col}", 0) AS balance, '
                    f'COALESCE("{bank_col}", 0) AS bank FROM users'
                )
            )
            report["tables"]["users"] = {"source": len(rows), "target": 0}
            if not dry_run:
                for row in rows:
                    balance = max(0, int(row["balance"] or 0))
                    bank = max(0, int(row["bank"] or 0))
                    target_conn.execute(
                        "INSERT INTO users(user_id, balance, bank) VALUES(?, ?, ?) "
                        "ON CONFLICT(user_id) DO UPDATE SET balance=excluded.balance, bank=excluded.bank",
                        (int(row["uid"]), balance, bank),
                    )
                report["tables"]["users"]["target"] = target_conn.execute(
                    "SELECT COUNT(*) FROM users"
                ).fetchone()[0]

    if "transactions" in source_tables:
        tx_columns = table_columns(source_conn, "transactions")
        if {"user_id", "amount"}.issubset(tx_columns):
            rows = list(
                source_conn.execute(
                    "SELECT user_id, amount, kind, balance_after, created_at, note "
                    "FROM transactions"
                )
            )
            report["tables"]["transactions"] = {"source": len(rows), "target": 0}
            if not dry_run:
                for row in rows:
                    target_conn.execute(
                        "INSERT INTO transactions"
                        "(user_id, kind, amount, balance_after, created_at, note)"
                        " VALUES(?, ?, ?, ?, ?, ?)",
                        (
                            int(row["user_id"]),
                            str(row["kind"] or "migrated"),
                            int(row["amount"] or 0),
                            int(row["balance_after"] or 0),
                            float(row["created_at"] or 0),
                            str(row["note"] or "migrated from economy.db"),
                        ),
                    )

    if not dry_run:
        target_conn.commit()

    source_balance = 0
    if "users" in source_tables:
        source_columns = table_columns(source_conn, "users")
        balance_col = "balance" if "balance" in source_columns else "wallet"
        bank_col = "bank" if "bank" in source_columns else "bank"
        if balance_col in source_columns:
            source_balance = source_conn.execute(
                f"SELECT COALESCE(SUM({balance_col}), 0) "
                f"+ COALESCE(SUM({bank_col}), 0) FROM users"
            ).fetchone()[0] if bank_col in source_columns else source_conn.execute(
                f"SELECT COALESCE(SUM({balance_col}), 0) FROM users"
            ).fetchone()[0]
    target_balance = (
        source_balance
        if dry_run
        else target_conn.execute(
            "SELECT COALESCE(SUM(balance), 0) + COALESCE(SUM(bank), 0) FROM users"
        ).fetchone()[0]
    )

    report["source_total_money"] = int(source_balance)
    report["target_total_money"] = int(target_balance)
    report["money_delta"] = int(target_balance - source_balance)

    source_conn.close()
    target_conn.close()
    return report


def main() -> int:
    parser = argparse.ArgumentParser(description="Migrate legacy KaiAI economy.db")
    parser.add_argument("--source", default="economy.db")
    parser.add_argument("--target", default="kai.sqlite3")
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--resume", action="store_true")
    parser.add_argument("--report", default="migration_report.json")
    args = parser.parse_args()

    source = Path(args.source)
    target = Path(args.target)
    if not source.exists():
        raise SystemExit(f"Source database not found: {source}")
    if not args.dry_run:
        target.parent.mkdir(parents=True, exist_ok=True)

    report = migrate(source, target, args.dry_run)
    if not args.dry_run and report["money_delta"] != 0:
        raise SystemExit(
            f"Money mismatch: source={report['source_total_money']} "
            f"target={report['target_total_money']} delta={report['money_delta']}"
        )

    report_path = Path(args.report)
    report_path.parent.mkdir(parents=True, exist_ok=True)
    report_path.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
