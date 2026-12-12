# OpenTelex — kế hoạch làm lại

Bản fork của tuyenvm/OpenKey, rút gọn: chỉ macOS trên Mac chip Apple (M1 trở lên, không Intel; 2026-11-20) (không Windows: thư mục `windows/` chỉ còn `.gitkeep`), chỉ Telex, chỉ Unicode, không gõ tắt, ghi nhớ Việt/Anh theo app và theo trang web, UI mới, ký + notarize bằng Developer ID của mình, CI tự build/release từ GitHub.

Thiết kế UI: `docs/redesign/index.html` (mở trực tiếp bằng trình duyệt, có ô gõ thử Telex).

---

## 1. Hiện trạng (tóm tắt audit)

- Tất cả code ở `Sources/OpenKey/`: `engine/` (C++ ~3.300 dòng, dùng chung mac + win), `macOS/` (Obj-C/Obj-C++, storyboard 222K), `win32/` (VS solution), `linux/` (chỉ có README).
- Xcode project chỉ có **1 target**. Helper "khởi động cùng macOS" và app updater **không được build** → 2 tính năng này đang hỏng sẵn.
- Signing: team `8S7348QV8Q` (của tác giả gốc), Automatic, không hardened runtime, không notarize. Bundle id `com.tuyenmai.openkey`.
- Update: đọc `raw.githubusercontent.com/tuyenvm/OpenKey/master/version.json`, nút "Có" gọi một `OpenKeyUpdate.app` không tồn tại.
- Ghi nhớ theo app: `engine/SmartSwitchKey.cpp`, map `bundleId → (vLanguage | vCodeTable<<1)`, lưu blob nhị phân ở UserDefaults `smartSwitchKey`. Chưa có gì theo trang web.
- Event tap: `kCGSessionEventTap`, **không xử lý** `kCGEventTapDisabledByTimeout` → nguyên nhân kiểu "tự nhiên không gõ được nữa".
- Spotlight fix (commit a582ac4) dò cửa sổ tên `"Spotlight"` bằng `CGWindowListCopyWindowInfo` ở **mỗi phím** (tốn), và **trên macOS 27 Spotlight đã chuyển sang `Siri AI.app` (`com.apple.campo`)** nên check này không còn khớp → lỗi lặp chữ trong Spotlight.
- Bug nhỏ: `AppDelegate.m:294` ghi `vCodeTable` vào key `SwitchKeyStatus`; `:301` ghi nhầm vào `SendKeyStepByStep`; `CFRelease` sai trong `vOtherLanguage`.
- Rác commit: `.DS_Store`, `xcuserdata/` (~430K), `vi-VN.lproj/Main.strings` không dùng, EventKit link thừa.

## 2. Học gì từ Vikey (và các bản kế nhiệm Gõ Nhanh, XKey)

Vikey cũng là fork của OpenKey (GPL-3.0) và đã bỏ đúng những thứ mình định bỏ (VNI, bảng mã, gõ tắt, chuyển mã). Lấy:

| Lấy | Lý do |
|---|---|
| Bật lại tap khi bị disable + watchdog 2s + dừng/chạy lại khi sleep/wake | Sửa lỗi "đang gõ thì tắt" |
| Gắn tag `kCGEventSourceUserData` cho event tự gửi | Bỏ qua event của mình rẻ và chắc hơn so với so state id |
| Cache app/Spotlight mỗi phím, bỏ qua cửa sổ status bar | Nhanh hơn, hết nhận nhầm Spotlight |
| Ghi nhớ theo site, key `bundleId|host` (bỏ `www.`), check lại 0.25s sau click / ⌘L / ⌘T / ⌃Tab | Đúng mục tiêu per-website |
| Enter không bao giờ tự sửa từ; gửi lại Return/Tab kèm modifier sau khi restore | Hết lỗi omnibox "ver"+Enter → "vẻ" |
| Danh sách ứng dụng loại trừ (Remote Desktop, Parallels…) | Đơn giản, hữu ích |
| Format test `keys → expected` + job CI chạy test | Bảo vệ engine khi rút gọn |
| SwiftUI `MenuBarExtra` + `Form(.grouped)`, SMAppService, migrate prefs OpenKey | UI mới |

Không lấy: auto-switch Việt/Anh theo từ điển (lớn, đổi hành vi gõ), teencode, emoji, typing log, iOS/Android.

Từ Gõ Nhanh / XKey (đã xử lý macOS 26–27):
- **Chọn cách chèn chữ theo app + AX role** của ô đang focus: Spotlight/Siri AI → ghi thẳng qua AX (`kAXValue` + `kAXSelectedTextRange`, nhớ đơn vị UTF-16 và NFC); `AXComboBox`/`AXSearchField` → Shift+Left rồi gõ đè; thanh địa chỉ trình duyệt → tiền tố ký tự rỗng (như `SendEmptyCharacter` hiện có) + delay vài ms; Electron/terminal → delay dài hơn; Adobe → mỗi event 1 ký tự.
- **Secure Input**: không cố vượt; phát hiện bằng `IsSecureEventInputEnabled()` và hiện "đang bị chặn bởi <app>".
- **Quyền**: kiểm tra cả `AXIsProcessTrusted()` và `CGPreflightPostEventAccess()`; poll định kỳ, gỡ tap ngay khi mất quyền (nếu không, cả hệ thống có thể treo input). Quyền TCC gắn với chữ ký → luôn ký Developer ID cố định, kể cả bản dev.

## 3. Lấy URL trang web (per-website)

1. **AX trước** (không có hộp thoại xin quyền): từ phần tử đang focus đi ngược lên đến `AXWebArea`, đọc `AXURL`. Chromium hỗ trợ chắc chắn; Safari cần thử thực tế.
2. **AppleScript dự phòng** (Safari: `URL of current tab of front window`; Chrome/Arc/Edge/Brave: `URL of active tab of front window`): cần entitlement `com.apple.security.automation.apple-events` + `NSAppleEventsUsageDescription`, mỗi trình duyệt hỏi quyền 1 lần. Chạy trên queue riêng, **không bao giờ** trong callback của tap.
3. Cache host; refresh khi đổi app, khi click chuột, sau ⌘L/⌘T/⌃Tab, và poll 1s chỉ khi trình duyệt đang ở trước.
4. Tab không phải http(s) → dùng mục của cả app. Firefox: chỉ theo app.
5. Engine là biến global, không thread-safe → mọi thay đổi chế độ phải chạy trên main thread.

## 4. Cấu trúc thư mục đề xuất

```
OpenTelex/
├── Makefile
├── README.md  CHANGELOG.md  LICENSE
├── core/                         # engine Rust mới (xem mục 7), crate staticlib + C ABI
│   ├── Cargo.toml
│   ├── src/{lib.rs,ffi.rs,telex.rs,syllable.rs,resolve.rs,learn.rs,lexicon.rs}
│   ├── data/                     # danh sách âm tiết VN, từ tiếng Anh + thuật ngữ IT
│   └── tests/rules.tsv           # "keys<TAB>expected<TAB>type"
│   └── tests/legacy/             # C++ của OpenKey, chỉ làm oracle cho differential test
├── macos/
│   ├── project.yml               # XcodeGen; .xcodeproj sinh ra, không commit
│   ├── OpenTelex/
│   │   ├── App/                  # OpenTelexApp.swift, Info.plist, OpenTelex.entitlements
│   │   ├── Core/                 # EventTap.m, TextInjector.m, InjectionPolicy.swift (gọi engine Rust qua C ABI)
│   │   ├── Context/              # FrontAppMonitor, BrowserURLResolver (AX + AppleScript), ContextStore
│   │   ├── MenuBar/              # MenuBarExtra(.window) popover
│   │   ├── Settings/             # SettingsModel + các pane: General, Typing, Memory, Compat, About
│   │   ├── Permissions/          # Accessibility, Automation, Secure Input
│   │   ├── Update/               # Sparkle
│   │   └── Resources/Assets.xcassets
│   └── OpenTelexTests/
├── windows/                      # trống (.gitkeep); mã Windows của OpenKey đã xoá
├── scripts/
│   ├── build.sh                  # xcodebuild + strip + sign inside-out + notarize + staple + dmg
│   ├── appcast.sh                # Sparkle generate_appcast
│   ├── release.sh                # gh release create
│   ├── lib/signing-identity.sh   # copy từ continuo (chọn cert theo SHA-1)
│   ├── check-entitlements.sh
│   └── ci-select-xcode.sh
├── .github/workflows/
│   ├── ci.yml                    # PR: engine tests + build unsigned
│   └── release.yml               # tag v*: ký, notarize, DMG, appcast, GitHub Release
└── docs/
    ├── PLAN.md
    └── redesign/index.html
```

Xoá: `Sources/OpenKey/linux/`, `engine/platforms/linux.h`, nhánh `#ifdef LINUX` trong `DataType.h`, `Macro.*`, `ConvertTool.*`, `macOS/OpenKeyHelper/`, storyboard, các view controller Obj-C cũ, `version.json`, `macOS_Build.md`.

## 5. Signing, notarize, Makefile, CI (lấy từ continuo)

- Identity `Developer ID Application: Hieu Vu (S5PPDYUJ5F)`, team `S5PPDYUJ5F`, Manual signing, Hardened Runtime. Chọn cert theo SHA-1 bằng `scripts/lib/signing-identity.sh` của continuo.
- Bundle id mới đề xuất: `dev.hieuvd.opentelex` (đổi id → UserDefaults mới; viết migrate một lần từ domain `com.tuyenmai.openkey`).
- Entitlements: không sandbox; `com.apple.security.automation.apple-events` (cho per-site AppleScript). Sửa `check-entitlements.sh` cho danh sách này.
- Ký inside-out (Sparkle XPC, Autoupdate, framework) rồi ký app, `notarytool submit --wait` với keychain profile `opentelex-notary`, `stapler staple`, `spctl -a` phải "accepted", DMG bằng `hdiutil` (như continuo).
- **Update**: Sparkle 2, `SUFeedURL = https://github.com/hieudvu/OpenTelex/releases/latest/download/appcast.xml`. Không cần R2. `appcast.xml` là asset của mỗi GitHub Release.

Makefile:

| Target | Làm gì |
|---|---|
| `make b` | Build Release arm64, ký, notarize, staple, DMG vào `build/dist/`, rồi cài vào `/Applications` và mở lại (trừ trên CI) |
| `make dev` | Build Debug, ký Developer ID (để không mất quyền Trợ năng mỗi lần build), chạy app |
| `make test` | Build và chạy `engine/tests` |
| `make release VERSION=3.0.0` | Cập nhật version, tag `v3.0.0`, push → CI làm phần còn lại |
| `make clean` | Xoá `build/` |

GitHub Actions:
- `ci.yml` (push/PR): `make test` + `xcodebuild CODE_SIGNING_ALLOWED=NO`.
- `release.yml` (push tag `v*`, `macos-15`): chọn Xcode mới nhất → import cert vào keychain tạm → tạo notary profile → `make b` → `scripts/appcast.sh` → `gh release create` với DMG, `.sha256`, `appcast.xml`.
- Secrets: `APPLE_CERTIFICATE_BASE64`, `APPLE_CERTIFICATE_PASSWORD`, `KEYCHAIN_PASSWORD`, `APPLE_ID`, `APPLE_APP_SPECIFIC_PASSWORD`, `SPARKLE_PRIVATE_KEY` (tạo key EdDSA mới riêng cho OpenTelex).

## 6. Các giai đoạn

1. **Dọn repo**: dời thư mục theo mục 4, `.gitignore` cho Xcode, xoá linux/xcuserdata/.DS_Store. Build vẫn chạy như cũ.
2. **Pipeline**: XcodeGen project, bundle id + team mới, hardened runtime, scripts + Makefile + 2 workflow. Ra `v3.0.0-beta.1` gần như y hệt bản cũ để kiểm chứng ký/notarize/update.
3. **Lớp Swift quanh engine**: định nghĩa protocol `TypingEngine` (key in → hành động: xoá n ký tự, chèn chuỗi). Bọc engine C++ cũ vào đó. **Không** đầu tư sửa sâu engine C++: chỉ cố định Unicode, tắt macro/VNI qua cấu hình, vì nó sẽ bị thay.
4. **Độ tin cậy macOS**: re-enable tap + watchdog, tag event, nhận diện Spotlight/Siri AI/Raycast/Alfred qua AX thay vì window list, `InjectionPolicy` theo app + role, Secure Input, poll quyền, SMAppService.
5. **Ghi nhớ theo app + web**: `ContextStore` lưu `[String: Bool]` (JSON trong Application Support), `BrowserURLResolver`, mục "Nhớ … cho trang này" trong menu.
6. **UI SwiftUI** (cửa sổ Cài đặt xong 2026-11-21: `macos/OpenTelex/Settings/`, bỏ storyboard và các view controller Obj-C; app shell viết lại bằng Swift (`macos/OpenTelex/App/`: AppDelegate, StatusMenu, MainMenu, Defaults), bỏ AppDelegate.m / OpenKeyManager / MJAccessibilityUtils của OpenKey; phần C chỉ còn `EventTap.m` (đổi tên từ OpenKey.m); menu thanh menu rút gọn theo mock. nhớ theo trang web xong 2026-11-21: đọc host qua AX (`AXDocument` của cửa sổ, hoặc `AXURL` của `AXWebArea`), lưu `bundleId|host` cạnh các app, kiểm tra lại sau click / ⌘L / ⌘T / ⌘W / ⌃Tab / Return và mỗi 1s khi trình duyệt ở trước; chưa có AppleScript dự phòng; danh sách "Không bao giờ gõ tiếng Việt". Chưa làm: onboarding cấp quyền, cách gửi chữ theo từng app) theo `docs/redesign/index.html`: menu thanh menu (NSMenu), cửa sổ Cài đặt kiểu System Settings, onboarding cấp quyền, icon mới "Mũ nổi" (đã dựng xong: `assets/app-icon/`, build bằng `scripts/build-app-icons.sh` → `Assets.car` Liquid Glass cho macOS 26/27 + `OpenTelexLegacy.icns` cho macOS 15).
7. **Engine Rust** (mục 7): xong (2026-11-20). `engine/` (syllable, telex, session, ffi), golden test cho ~8.200 âm tiết thật, differential test với C++ trong CI. App không còn dòng C++ nào: `OpenKey.m` (Obj-C) gọi thẳng C ABI của Rust; mã phím mac và nhớ Việt/Anh theo app (định dạng blob `smartSwitchKey` cũ, giữ được cài đặt) cũng ở Rust. Gõ tắt, công cụ chuyển mã và bảng mã đã xoá khỏi app. Engine C++ cũ dời vào `engine/tests/legacy/` (cùng `engine/tests/oracle.cpp`), chỉ còn là oracle cho differential test.
8. **Tự sửa lỗi + học** theo `docs/AUTOCORRECT.md` mục 7: M0 (bảng va chạm + differential test) làm ngay trên engine C++ cũ; M1 loại A (sửa ngay lúc gõ) và M2 (nhớ theo chuỗi phím) bật mặc định; M3 loại B là Beta tự bật.
9. **Windows**: từng bỏ (2026-11-20), làm lại từ 2026-12-12 sau khi bản macOS ổn định. Không dùng mã Windows cũ của OpenKey: app viết bằng Rust trong `windows/`, gọi thẳng engine, x64 + ARM64.
   - Bản 1 (đã viết): low-level keyboard/mouse hook, `SendInput`, icon khay hệ thống, Alt+Z, tuỳ chọn mặc định như macOS, né ô gợi ý của trình duyệt/Excel, đứng ngoài máy ảo/remote desktop, lưu thói quen ở `%APPDATA%\OpenTelex`.
   - Cửa sổ cài đặt (đã viết): WinUI 3 + Native AOT, tiến trình riêng, chung `%APPDATA%\OpenTelex\settings.ini` với phần gõ. Không dùng Mica (vẽ trắng cả cửa sổ trong máy ảo VMware). Mở khi đăng nhập qua khoá `Run`.
   - Icon app: `windows/OpenTelex.ico`, cắt từ icon macOS (`windows/make-icon.ps1`), gắn vào cả hai exe. Mở `OpenTelex.exe` bằng tay thì hiện cửa sổ cài đặt; lúc đăng nhập (`--background`) thì chỉ nằm ở khay.
   - Log phím DevTools như macOS (`windows/src/keylog.rs`): bản build không có `-Version` ghi `%APPDATA%\OpenTelex\Logs\keys-<ngày>.log` (+ `keys-latest.log`), giữ 7 ngày, bật/tắt và mở thư mục từ menu ở khay. Bản release không có.
   - Release: job `windows` trong `release.yml` chạy sau job macOS, đính `OpenTelex-<version>-windows-{x64,arm64}.zip` (+ `.sha256`) vào cùng release, số phiên bản lấy từ tag. CI Windows giữ zip 14 ngày để thử.
   - Chưa làm: danh sách đã học, nhớ Việt/Anh theo app và trang web, sửa lại từ đã có trên màn hình (UI Automation), ô mật khẩu, app chạy quyền Administrator, ký code (SmartScreen sẽ cảnh báo) + installer + tự cập nhật.

## 7. Engine: viết lại bằng Rust

**Quyết định: viết lại bằng Rust, nhưng làm sau UI + cấu trúc, và thay qua một interface để không phải làm hai lần.**

Vì sao không giữ C++:
- Engine OpenKey dùng biến global (`static int i, j, k…`), `handleMainKey` dài, không có test nào. Thêm một lớp xử lý theo từ (sửa lỗi, học, giữ từ tiếng Anh) vào đó rất dễ vỡ.
- Rút gọn C++ (bỏ VNI, bảng mã, macro) rồi lại viết lại là làm hai lần.

Vì sao Rust thay vì Swift:
- Gọi từ Swift qua C ABI (`staticlib` + `cbindgen`), tách rời hẳn phần app.
- `cargo test`, property test, fuzz: rất hợp để kiểm hàng chục nghìn chuỗi phím.
- Không runtime, độ trễ mỗi phím vẫn ở mức micro giây.
- Có tiền lệ: Gõ Nhanh dùng engine Rust không dependency, build `staticlib` cho macOS/Windows/Linux, kèm ~1MB test (22k từ tiếng Việt, 100k từ tiếng Anh). Học cách họ test, không chép kiến trúc (engine của họ dồn vào một file 430KB).
- Chi phí: cần rustup (target `aarch64-apple-darwin`) trong Makefile/CI; ranh giới FFI phải giữ nhỏ.

Giảm rủi ro khi thay engine: **differential test**. Một harness đưa cùng chuỗi phím vào engine C++ cũ và engine Rust, so kết quả. Bộ dữ liệu: mọi âm tiết tiếng Việt hợp lệ × các thứ tự gõ Telex khác nhau (`vieejt`, `vieetj`, `vietej`…), cộng danh sách từ tiếng Anh. Chỉ chấp nhận khác biệt đã ghi rõ là cố ý.

Kiến trúc engine mới (mỗi lớp test riêng được):

| Lớp | Việc |
|---|---|
| `telex` | Máy trạng thái thuần cho một từ: phím → (phụ âm đầu, nguyên âm, phụ âm cuối, dấu, móc/mũ). Không global, có `Engine` struct. Chứa luôn các luật "dễ tính" loại A (sửa ngay lúc gõ). |
| `syllable` | Luật âm tiết tiếng Việt (bộ rộng sinh từ luật + bộ hẹp đã kiểm chứng làm đích sửa), dấu hợp lệ (vần tắc -c, -ch, -p, -t chỉ đi với sắc/nặng), vị trí dấu cũ/mới. |
| `resolve` | Khi hết từ: giữ tiếng Việt hợp lệ như đã gõ → giữ phím gốc nếu là từ tiếng Anh → bản sửa → trả phím gốc. Bảng va chạm Anh–Việt đi kèm. |
| `learn` | Nhớ theo từng chuỗi phím từ tín hiệu rõ ràng (gõ đúp phím dấu, hoàn tác rồi gõ lại). File phẳng dạng rõ, từ vựng đóng, không lưu câu hay cặp từ. |

Vi-lish khác auto-switch của Vikey: chế độ gõ **không bao giờ tự đổi**. Engine chỉ quyết định cho từng từ là bỏ dấu hay giữ nguyên, nên gõ "deploy cái này" vẫn ở chế độ tiếng Việt.

Chi tiết thiết kế tự sửa lỗi + tự học: `docs/AUTOCORRECT.md` (v2, đã sửa theo `docs/AUTOCORRECT-REVIEW.md`).

## 8. Cần bạn chốt

1. "Simple Telex" mặc định là **Simple Telex 1** (w đứng riêng không thành ư) đúng không? Có giữ cả Telex đầy đủ và Simple Telex 2 không?
2. ~~macOS tối thiểu~~ → **Đã chốt: macOS 15 trở lên**, hỗ trợ 15, 26, 27 (Liquid Glass).
3. Bundle id `dev.hieuvd.opentelex` và có cần migrate cài đặt từ OpenKey cũ không?
4. Update: Sparkle (tự tải và cài) hay chỉ check GitHub API rồi mở trang Release?
5. Giữ các tuỳ chọn tuỳ chọn: Gõ nhanh (cc=ch…), z/f/w/j làm phụ âm, tương thích Dvorak — giữ hay bỏ? Đã quyết: bỏ "Phụ âm đầu" (f→ph, j→gi, w→qu), "Phụ âm cuối" (g→ng, h→nh, k→ch) và cả "Gõ nhanh phụ âm" (cc→ch, nn→ng…: phím đầu gõ đúp luôn là gõ lỡ, "ccos" → có; viết tắt như ko, dc, đc giữ nguyên); "Viết hoa chữ cái đầu câu" và z/f/w/j bật mặc định.
