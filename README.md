# OpenTelex

Bộ gõ tiếng Việt cho macOS, chỉ Telex. Đây là bản fork cá nhân của [OpenKey](https://github.com/tuyenvm/OpenKey) (Tuyến Mai, GPL-3.0), đã lược bỏ những gì không dùng.

[Tải bản mới nhất](https://github.com/hieudvu/OpenTelex/releases/latest)

- **Kiểu gõ:** Telex, Simple Telex 1 (mặc định), Simple Telex 2.
- **Bảng mã:** chỉ Unicode dựng sẵn. Không có gõ tắt, không có công cụ chuyển mã.
- **Thanh menu:** biểu tượng Vi / En (template), hiển thị đúng trên macOS 15, 26, 27.
- **Cập nhật:** tự kiểm tra bản mới qua Sparkle, lấy từ GitHub Releases của repo này.
- **Yêu cầu:** macOS 15 trở lên, quyền Trợ năng (Accessibility).

Kế hoạch tiếp theo nằm ở [docs/PLAN.md](docs/PLAN.md): ghi nhớ Việt/Anh theo app và theo trang web, giao diện cài đặt native, tự sửa lỗi gõ (vi-lish). Thiết kế tự sửa lỗi ở [docs/AUTOCORRECT.md](docs/AUTOCORRECT.md), mock giao diện ở [docs/redesign/index.html](docs/redesign/index.html).

## Thư mục

| Đường dẫn | Nội dung |
|---|---|
| `engine/` | Engine Telex viết bằng Rust (crate `opentelex-engine`, `staticlib` + C ABI ở `engine/include/opentelex_engine.h`). App gọi qua `macos/OpenTelex/EngineBridge.cpp` |
| `legacy-engine/` | Engine C++ của OpenKey: app không còn dùng `Engine.cpp`; giữ làm oracle cho differential test và các file phụ (`Vietnamese.cpp`, `SmartSwitchKey.cpp`) app vẫn link |
| `macos/` | App macOS. `project.yml` (XcodeGen) sinh ra `OpenTelex.xcodeproj` (không commit) |
| `windows/` | Mã nguồn Windows gốc của OpenKey, chỉ để tham khảo. Không build, không CI, không phát hành |
| `assets/app-icon/` | Icon "Mũ nổi": `.icon` Liquid Glass, `.icns` cho macOS 15, icon Vi/En. `build/` được commit |
| `scripts/` | Build, ký, notarize, appcast, release |
| `docs/` | Kế hoạch, thiết kế |

## Build

Cần Xcode 26+, `brew install xcodegen` và Rust cài qua rustup có cả hai target (bản Release là universal):

```sh
brew install rustup && rustup-init -y      # rust của Homebrew chỉ có target arm64, không build được x86_64
rustup target add aarch64-apple-darwin x86_64-apple-darwin
```

Xcode chạy `scripts/build-engine.sh` trước mỗi lần build để dựng `libopentelex_engine.a` cho đúng các arch đang build.

```sh
make dev                # bản Debug, ký Developer ID (giữ quyền Trợ năng qua các lần build), rồi chạy
make b                  # Release universal: ký, notarize, staple, DMG -> build/dist/ (luôn notarize)
make project            # chỉ sinh lại macos/OpenTelex.xcodeproj
make icons              # build lại icon (cần Chrome/Edge và Pillow)
make test               # cargo test + differential test với engine C++ cũ
```

Differential test (`engine/tests/differential.sh`) cho cùng chuỗi phím vào engine C++ cũ và engine Rust: engine mới phải gõ đúng ít nhất bằng số âm tiết thật mà engine cũ gõ đúng, không được hỏng âm tiết nào ngoài `engine/tests/allowed-regressions.tsv`, và không được biến đổi nhiều từ tiếng Anh hơn engine cũ. Nó cũng kiểm tra `EngineBridge.cpp` gõ y hệt engine, tức là app chạy đúng engine đã được test.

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
