# Rehearsal và cutover

1. Sao lưu `economy.db` và dữ liệu Discord trước cutover.
2. Chạy thử migration:

```bat
python kai-ai\tools\migrate_from_python\migrate.py --source economy.db --target data\kai.sqlite3 --dry-run --report migration_report.json
```

3. Dừng bot Python.
4. Chạy migration thật. Script dừng nếu tổng tiền lệch tuyệt đối:

```bat
python kai-ai\tools\migrate_from_python\migrate.py --source economy.db --target data\kai.sqlite3 --report migration_report.json
```

5. Kiểm tra `migration_report.json`: `money_delta == 0`, số dòng bảng đã đối chiếu.
6. Bật `kai.exe`, kiểm tra `/healthz`, `/readyz` và slash command.
7. Theo dõi 24 giờ. Giữ bản backup Python không chạy 7 ngày.
