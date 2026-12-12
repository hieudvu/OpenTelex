# OpenTelex

Bộ gõ tiếng Việt cho macOS, chỉ Telex. Đây là bản fork cá nhân của [OpenKey](https://github.com/tuyenvm/OpenKey) (Tuyến Mai, GPL-3.0), đã lược bỏ những gì không dùng.

[Tải bản mới nhất](https://github.com/hieudvu/OpenTelex/releases/latest)

- **Kiểu gõ:** Telex, Simple Telex 1 (mặc định), Simple Telex 2.
- **Bảng mã:** chỉ Unicode dựng sẵn. Không có gõ tắt, không có công cụ chuyển mã.
- **Thanh menu:** biểu tượng Vi / En (template), hiển thị đúng trên macOS 15, 26, 27.
- **Cập nhật:** tự kiểm tra bản mới qua Sparkle, lấy từ GitHub Releases của repo này.
- **Yêu cầu:** Mac chip Apple (M1 trở lên), macOS 15 trở lên, quyền Trợ năng (Accessibility). Không hỗ trợ Mac Intel.

Kế hoạch tiếp theo nằm ở [docs/PLAN.md](docs/PLAN.md): ghi nhớ Việt/Anh theo app và theo trang web, giao diện cài đặt native, tự sửa lỗi gõ (vi-lish). Thiết kế tự sửa lỗi ở [docs/AUTOCORRECT.md](docs/AUTOCORRECT.md), mock giao diện ở [docs/redesign/index.html](docs/redesign/index.html).

## Thư mục

| Đường dẫn | Nội dung |
|---|---|
| `engine/` | Engine viết bằng Rust (crate `opentelex-engine`, `staticlib` + C ABI ở `engine/include/opentelex_engine.h`): Telex, mã phím mac, nhớ Việt/Anh theo app và trang web. Event tap `macos/OpenTelex/EventTap.m` gọi thẳng vào đây; phần còn lại của app là Swift (`macos/OpenTelex/App`, `macos/OpenTelex/Settings`). `engine/tests/legacy/` + `engine/tests/oracle.cpp` là engine C++ cũ của OpenKey, chỉ dùng làm mốc so sánh trong differential test |
| `macos/` | App macOS. `project.yml` (XcodeGen) sinh ra `OpenTelex.xcodeproj` (không commit) |
| `windows/` | App Windows (đang làm, chưa ký code): Rust, keyboard hook + `SendInput`, icon ở khay hệ thống, cửa sổ cài đặt WinUI 3 (`windows/settings`, Native AOT), Alt+Z đổi Việt/Anh. Build: `powershell -File windows/build.ps1 [-Arch x64] [-Version 3.0.1] [-Zip]` → `windows/dist/<arch>/` (cần Rust, .NET 10 SDK, Visual Studio Build Tools). Tag `v*` thì release kèm zip x64 + ARM64 |
| `assets/app-icon/` | Icon "Mũ nổi": `.icon` Liquid Glass, `.icns` cho macOS 15, icon Vi/En. `build/` được commit |
| `scripts/` | Build, ký, notarize, appcast, release |
| `docs/` | Kế hoạch, thiết kế |

## Build

Cần Mac chip Apple, Xcode 26+, `brew install xcodegen` và Rust (`brew install rustup && rustup-init -y`). App chỉ build cho arm64.

Xcode chạy `scripts/build-engine.sh` trước mỗi lần build để dựng `libopentelex_engine.a` cho đúng các arch đang build.

```sh
make dev                # bản Debug, ký Developer ID (giữ quyền Trợ năng qua các lần build), rồi chạy
make b                  # bản DevTools Release arm64 (có log phím): ký, notarize, staple, DMG -> build/dist/, rồi cài vào /Applications và mở lại
make project            # chỉ sinh lại macos/OpenTelex.xcodeproj
make icons              # build lại icon (cần Chrome/Edge và Pillow)
make test               # cargo test + differential test với engine C++ cũ
```

Test engine (`make test`, chạy cả trong CI):

- `cargo test`: mọi âm tiết thật (~8.200) với mọi kiểu gõ và tuỳ chọn (kể cả "khôi phục nếu sai chính tả" không được phá từ thật), các luật hành vi ở `engine/tests/golden/rules.tsv`, ~92.000 chuỗi phím ngẫu nhiên trên 768 tổ hợp tuỳ chọn (không panic, engine luôn khớp với chữ trên màn hình, kết quả vừa với giới hạn app gửi được), C ABI.
- Differential (`engine/tests/differential.sh`): cùng chuỗi phím vào engine C++ cũ và engine Rust, 7 bộ tuỳ chọn × các bộ dữ liệu có đáp án (âm tiết thật gõ nhiều cách, viết hoa, câu có dấu câu, sửa bằng ⌫, từ mượn, w/[ ] đứng riêng). Engine mới phải đúng ít nhất bằng engine cũ, không được sai ca nào engine cũ đúng (trừ các ca ghi rõ lý do ở `engine/tests/allowed-regressions.tsv`), và không được biến đổi nhiều từ tiếng Anh hơn.

### Log phím (bản DevTools)

`make b` và `make dev` dựng bản DevTools, giống `make b` của Continuo: mỗi phím app thấy, câu trả lời của engine và những gì được gửi vào app (số ⌫, chữ, mẹo né ô gợi ý) được ghi mỗi thứ một dòng vào `~/Library/Logs/OpenTelex/keys-<ngày>.log` (`keys-latest.log` là hôm nay), giữ 7 ngày. Gặp lỗi gõ thì cho agent đọc file đó, ví dụ `grep -B2 -A6 "'s'" ~/Library/Logs/OpenTelex/keys-latest.log`.

- Không ghi gì khi macOS bật nhập bảo mật (ô mật khẩu, Secure Keyboard Entry); phím tắt chỉ ghi mã phím.
- Tắt/bật ở menu "Ghi log phím (DevTools)", mở thư mục bằng "Mở thư mục log phím".
- Bản phát hành (`make release`, CI) không có: `scripts/build.sh` chỉ biên dịch log khi `DEVTOOLS=1` và kiểm tra binary, `release.sh` luôn build với `DEVTOOLS=0`.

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

Bảng tần suất từ của bộ tự sửa lỗi (`engine/src/data/`) lấy từ [FrequencyWords](https://github.com/hermitdave/FrequencyWords) của Hermit Dave (dữ liệu OpenSubtitles 2018), giấy phép [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Danh sách từ tiếng Anh được lọc thêm bằng bộ kiểm tra chính tả của macOS. Tần suất tiếng Anh lấy mức cao hơn giữa nguồn đó và [wordfreq](https://github.com/rspeer/wordfreq) của Robyn Speer (CC BY-SA 4.0). Cách tạo lại: `engine/tests/gen_autocorrect_data.py`. Bảng cặp từ tiếng Anh (`engine/src/data/en_pairs.bin`) dựng từ câu tiếng Anh của [Tatoeba](https://tatoeba.org), giấy phép [CC BY 2.0 FR](https://creativecommons.org/licenses/by/2.0/fr/); cách tạo lại: `engine/tests/gen_pairs.py`. Bảng cặp từ sửa lỗi phát âm vùng miền (`engine/src/data/vi_regional.tsv`) đếm từ [Leipzig Corpora Collection](https://wortschatz.uni-leipzig.de/en/download/Vietnamese) (vie_news_2022_300K, vie_wikipedia_2021_300K; D. Goldhahn, T. Eckart, U. Quasthoff, LREC 2012), giấy phép [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), và câu tiếng Việt của Tatoeba; cách tạo lại: `engine/tests/gen_regional.py`. Âm tiết hiếm có trong từ điển (`engine/src/data/vi_dictionary.txt`) lấy từ danh sách Viet74K của Hồ Ngọc Đức (phát hành theo GNU General Public License; bản đăng lại: [duyet/vietnamese-wordlist](https://github.com/duyet/vietnamese-wordlist)) qua `engine/tests/gen_dictionary_syllables.py`. Bảng cặp từ tiếng Việt (`engine/src/data/vi_pairs.bin`) đếm từ phụ đề tiếng Việt của bộ OpenSubtitles 2018 trên [OPUS](https://opus.nlpl.eu/) (phụ đề từ [opensubtitles.org](http://www.opensubtitles.org/); P. Lison, J. Tiedemann, *OpenSubtitles2016: Extracting Large Parallel Corpora from Movie and TV Subtitles*, LREC 2016) và câu tiếng Việt của Tatoeba; cách tạo lại: `engine/tests/gen_vi_pairs.py`. Danh sách viết tắt (`engine/src/data/vi_shorthand.txt`) do dự án tự soạn.
