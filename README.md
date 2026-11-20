# OpenTelex

Bộ gõ tiếng Việt cho macOS, chỉ Telex. Đây là bản fork cá nhân của [OpenKey](https://github.com/tuyenvm/OpenKey) (Tuyến Mai, GPL-3.0), đã lược bỏ những gì không dùng.

[Tải bản mới nhất](https://github.com/hieudvu/OpenTelex/releases/latest)

- **Kiểu gõ:** Telex, Simple Telex 1 (mặc định), Simple Telex 2.
- **Bảng mã:** chỉ Unicode dựng sẵn. Không có gõ tắt, không có công cụ chuyển mã.
- **Thanh menu:** biểu tượng Vi / En (template), hiển thị đúng trên macOS 15, 26, 27.
- **Cập nhật:** tự kiểm tra bản mới qua Sparkle, lấy từ GitHub Releases của repo này.
- **Yêu cầu:** macOS 15 trở lên, quyền Trợ năng (Accessibility).

Kế hoạch tiếp theo nằm ở [docs/PLAN.md](docs/PLAN.md): ghi nhớ Việt/Anh theo app và theo trang web, giao diện cài đặt native, engine Rust, tự sửa lỗi gõ (vi-lish). Thiết kế tự sửa lỗi ở [docs/AUTOCORRECT.md](docs/AUTOCORRECT.md), mock giao diện ở [docs/redesign/index.html](docs/redesign/index.html).

## Thư mục

| Đường dẫn | Nội dung |
|---|---|
| `legacy-engine/` | Engine C++ của OpenKey (dùng chung macOS/Windows) |
| `macos/` | App macOS. `project.yml` (XcodeGen) sinh ra `OpenTelex.xcodeproj` (không commit) |
| `windows/` | Mã nguồn Windows (giữ nguyên, chưa phát triển tiếp) |
| `assets/app-icon/` | Icon "Mũ nổi": `.icon` Liquid Glass, `.icns` cho macOS 15, icon Vi/En. `build/` được commit |
| `scripts/` | Build, ký, notarize, appcast, release |
| `docs/` | Kế hoạch, thiết kế |

## Build

Cần Xcode 26+ và `brew install xcodegen`.

```sh
make dev                # bản Debug, ký Developer ID (giữ quyền Trợ năng qua các lần build), rồi chạy
make b                  # Release universal: ký, notarize, staple, DMG -> build/dist/
make b NOTARIZE=0       # ký nhưng không notarize
make project            # chỉ sinh lại macos/OpenTelex.xcodeproj
make icons              # build lại icon (cần Chrome/Edge và Pillow)
```

Ký bằng "Developer ID Application: Hieu Vu (S5PPDYUJ5F)" (`scripts/lib/signing-identity.sh` chọn chứng chỉ còn hạn lâu nhất; ghi đè bằng `OPENTELEX_SIGN_IDENTITY=<sha1>`). Notarize dùng profile notarytool `continuo-notary` (ghi đè bằng `NOTARY_PROFILE=`).

## Phát hành

Push tag `vX.Y.Z` (hoặc `vX.Y.Z-beta.N`) lên GitHub. `.github/workflows/release.yml` sẽ build, ký, notarize, tạo `appcast.xml` rồi đăng GitHub Release kèm DMG.

Muốn phát hành từ máy local thì dùng `make release VERSION=X.Y.Z`. Lệnh này tự tạo tag và release; workflow CI thấy release đã có sẽ bỏ qua.

App đọc feed tại `https://github.com/hieudvu/OpenTelex/releases/latest/download/appcast.xml`. Bản beta là prerelease nên không xuất hiện ở `latest`.

Secrets cần đặt cho CI:

- `APPLE_CERTIFICATE_BASE64`, `APPLE_CERTIFICATE_PASSWORD`, `KEYCHAIN_PASSWORD`
- `APPLE_ID`, `APPLE_APP_SPECIFIC_PASSWORD`
- `SPARKLE_PRIVATE_KEY`: lấy bằng `generate_keys --account opentelex -x key.txt`, dán nội dung file vào secret rồi xoá file.

## Giấy phép

GPL-3.0, như OpenKey gốc. Xem [LICENSE](LICENSE).
