# ADR 0002: Giao thức tự cập nhật và cấu trúc `latest.json` (Self-Updater Contract)

- **Trạng thái:** Đã chấp nhận (Accepted)
- **Issues liên quan:** [#12](https://github.com/ctdoteam1110/ctdozlite/issues/12), [#29](https://github.com/ctdoteam1110/ctdozlite/issues/29)

## Bối cảnh

Ứng dụng phân phối nhiều định dạng gói cài đặt trên 3 hệ điều hành (`.deb`, `.rpm`, `.AppImage`, `.tar.gz`, `.exe` portable/setup, `.dmg` arm64/x86_64/universal). Trình tự cập nhật (`src/updater.rs`) cần một hợp đồng dữ liệu rõ ràng để xác thực toàn vẹn tệp tải về trước khi khởi chạy hoặc thay thế tệp thực thi.

## Quyết định

1. **Nguồn dữ liệu phát hành:**
   - CI xuất đồng thời `SHA256SUMS.txt` và `latest.json` trong mỗi GitHub Release.
   - `latest.json` tuân theo schema v1:
     ```json
     {
       "schema_version": 1,
       "version": "0.0.3",
       "tag_name": "v0.1.0",
       "published_at": "2026-04-19T00:00:00Z",
       "repository": "https://github.com/ctdoteam1110/ctdozlite",
       "release_url": "https://github.com/ctdoteam1110/ctdozlite/releases/tag/v0.1.0",
       "assets": [
         {
           "name": "ctdozlite-0.0.3-macos-arm64.dmg",
           "sha256": "<64-hex>",
           "size": 12345678,
           "browser_download_url": "https://github.com/ctdoteam1110/ctdozlite/releases/download/v0.1.0/ctdozlite-0.0.3-macos-arm64.dmg"
         }
       ]
     }
     ```
2. **Xác thực bảo mật (`src/updater.rs`):**
   - Kiểm tra tên tệp chống path traversal (`validate_asset_name`).
   - Giới hạn kích thước tải tối thiểu/tối đa và thời gian chờ (`DownloadLimits`).
   - Giới hạn nguồn URL cập nhật chỉ chấp nhận `https://` trên các tên miền phát hành chính thức của GitHub (`is_trusted_release_url`).
   - Đối chiếu mã băm `SHA-256` và chữ ký định dạng tệp (PE `MZ`, Mach-O/DMG, ELF/AppImage) trước khi ghi đĩa; giữ điểm mở rộng `RELEASE_SIGNING_PUBKEY_HEX` cho chữ ký Ed25519 khi khoá phát hành được cấu hình trong CI.
   - Với bản chạy ngay (Portable) trên cả Windows và Unix, dùng `staging_file` (`create_new(true)`, kiểm tra symlink) và tự động hoàn tác (rollback) nếu tiến trình mới khởi chạy thất bại.

