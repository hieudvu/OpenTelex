# OpenTelex — Tự sửa lỗi và tự học (thiết kế v2)

Viết lại theo `docs/AUTOCORRECT-REVIEW.md`. Mục tiêu: sửa lỗi gõ Telex, giữ nguyên từ tiếng Anh khi gõ lẫn Việt–Anh, **không** tự chuyển chế độ gõ, học từ người dùng, mọi thứ ở trên máy.

Nguyên tắc số một: **sửa nhầm một từ tiếng Anh tệ hơn bỏ sót mười lỗi Telex.** Cùng một chuỗi phím phải luôn ra cùng một kết quả (trừ khi người dùng đã dạy khác, và điều đó hiện trong danh sách).

## Trạng thái (2026-11-21): đã làm

Phần thiết kế bên dưới vẫn giữ để tham khảo. Đây là những gì đang chạy trong engine Rust (`engine/src/correct.rs`, gọi từ `session.rs` khi hết từ). Hai tuỳ chọn mới đều **bật** mặc định: `autocorrect` ("Tự sửa lỗi gõ") và `keep_english` ("Giữ nguyên từ tiếng Anh").

- **Sửa lỗi trượt (loại C, tự sửa luôn).** Một từ hết từ mà không phải âm tiết hợp lệ (hoặc có dấu mà không khớp chính xác) sẽ được thử mọi cách sửa cách nó một lỗi:
  - các kiểu lỗi: sót một phím, thừa một phím (gõ đúp), nhầm sang phím kề, đảo hai phím;
  - mỗi ứng viên được chấm bằng ln(tần suất) cộng chi phí của lỗi;
  - chỉ sửa khi ứng viên tốt nhất đủ phổ biến và hơn ứng viên thứ hai một khoảng rõ ràng;
  - ví dụ: `nguwowf` → người, `chuqa` → chưa.
- **Điều kiện để thử sửa.**
  - Hết từ bằng space , ? !
  - Từ dài 3–11 phím, toàn chữ thường (chữ hoa chỉ ở đầu câu).
  - Chưa sửa tay bằng ⌫.
  - Phím gốc không phải một từ tiếng Anh.
  - Có hai cụm nguyên âm thì chỉ sửa khi lỗi nằm ở phụ âm chen giữa. Ba cụm trở lên thì không sửa.
- **Giữ từ tiếng Anh, theo từng từ, không đổi chế độ gõ.**
  - So tần suất từ tiếng Anh với tần suất âm tiết tiếng Việt mà nó gõ ra, cộng ngữ cảnh của hai từ trước.
  - Một từ đã giữ là tiếng Việt có thể đổi sang tiếng Anh khi từ kế tiếp rõ ràng là tiếng Anh.
- **Hoàn tác bằng ⌫⌫.**
  - Lần ⌫ đầu xoá dấu cách. Lần thứ hai trả lại đúng chữ Telex đã gõ và giữ nguyên chữ đó.
  - Nếu gõ tiếp sau lần ⌫ đầu thì tiếp tục từ chữ trước khi sửa.
- **Thứ tự phím.** Người Việt thường gõ dấu thanh ở cuối từ (`lits`) và gõ đúp nguyên âm ngay lập tức (`maang`). Vì vậy `list`, `trust`, `meme`, `manga` nghiêng về đọc là tiếng Anh. Chữ viết tắt in hoa (`UX`, `ROAS`) chỉ ra một âm tiết hiếm thì được giữ nguyên.
- **Học thói quen** (`engine/src/learn.rs`, tuỳ chọn `learn`, menu "Học thói quen gõ", bật mặc định). Mỗi người gõ một kiểu, nên máy học riêng cho từng người:
  - **Sửa:** một chuỗi phím không ra từ nào, bị xoá rồi gõ lại thành một từ thật cách không quá 2 phím, được 1 điểm. Đủ 3 điểm thì những phím đó được tự sửa, và hoàn tác được bằng ⌫⌫.
  - **Phím gõ ra một từ thật khác** (`vij` gõ cho bị, nhưng `vij` cũng là vị): **không bao giờ sửa ở mọi chỗ**, vì không được đổi một từ người đó thật sự muốn thành từ khác. Chỉ sửa sau đúng từ đứng trước đã được sửa ít nhất hai lần (`đã vij` → đã bị; `mùi vij` vẫn là mùi vị). Không có từ đứng trước (đầu dòng, sau dấu phẩy) thì không học. Mỗi lần giữ nguyên từ thật sau từ đó, hoặc ⌫⌫ bản sửa, thì phải sửa thêm ba lần nữa ở đó mới bật lại.
  - **Để nguyên:** mỗi lần ⌫⌫ trả lại một từ đã sửa, **và người đó để nguyên chữ được trả lại**, thì được 2 điểm, nên hai lần là đủ. Nếu sau ⌫⌫ người đó xoá đi gõ từ khác thì không học gì. Hoàn tác một từ máy đã học sửa sẽ tắt luôn quy tắc đó.
  - **Từ riêng** (tên, địa danh, tiếng lóng: `kaya`): Telex ra một âm tiết hiếm thì ⌫⌫ trả lại đúng phím đã gõ. Làm vậy hai lần (hoặc xoá và gõ lại y hệt) thì từ đó được giữ nguyên từ đó về sau.
  - **Từ có trong hai thứ tiếng** (`car`/cả, `test`/tét): nhớ người đó muốn tiếng nào **sau từ đứng trước** (`đi car` khác `cả nhà`). Từ đứng trước chỉ được lưu dưới dạng băm có muối riêng của máy, không lưu chữ. Nhiều lần cùng một hướng thì nghiêng nhẹ về hướng đó ở mọi chỗ.
  - **Kiểu gõ:** đếm người đó hay trượt kiểu nào (phím kề, thừa, sót, đảo) để ưu tiên kiểu sửa đó, và hay đặt dấu thanh ở cuối hay ngay sau nguyên âm. Người luôn đặt dấu ở cuối thì `list` càng chắc là tiếng Anh. Người hay đặt dấu sớm thì vẫn tính như người bình thường (đo được: hạ mức đó làm `host` ra hót, mất từ tiếng Anh nhiều hơn số từ Việt cứu được).
  - Các thói quen trừ điểm lẫn nhau. Điểm phai dần, mỗi 45 ngày không gặp mất 1 điểm. Lưu tối đa 2000 thói quen và 4000 ngữ cảnh.
  - **Chỉ lưu từng từ đơn và phím đã gõ** cho từ đó, trên máy này (UserDefaults `Learned`). Không lưu câu, không lưu gì có số hay ký hiệu. Ô mật khẩu không bao giờ tới được engine, vì macOS chặn event tap khi bật secure input.
  - Xem và xoá trong menu "Đã học": bấm một dòng để quên dòng đó, hoặc "Quên tất cả".
  - Đo bằng `examples/learnsim.rs`: lỗi quen tay ra sai lần đầu từ 49,7% xuống 32,7%, không làm sai thêm từ tiếng Việt hay tiếng Anh nào (`engine/tests/bench/README.md`).
- **Nhận ra từ nước ngoài** (`engine/tests/train_lang_model.py` → `src/data/lang_model.bin`, 16 KB): hồi quy logistic trên n-gram 1–4 ký tự của phím gõ, học từ mọi cách gõ Telex của các âm tiết và từ tiếng Anh. Phím đọc rõ là nước ngoài (`jira`, `infra`) thì không autocorrect. Nếu Telex lại ra một âm tiết gần như không ai viết thì giữ nguyên phím (`Sapa`).
- **Cặp từ tiếng Anh** (`engine/tests/gen_pairs.py` → `src/data/en_pairs.bin`, 315 KB): 63 nghìn cặp hay đi liền nhau trong câu tiếng Anh của Tatoeba, chỉ những cặp có từ mà Telex đổi được. `Did you`, `a car`, `has been` nghiêng về tiếng Anh, cả với từ trước lẫn từ sau.
- **Dữ liệu.**
  - FrequencyWords (OpenSubtitles 2018, CC BY-SA 4.0): 8083 âm tiết và 41105 từ tiếng Anh, nhúng vào binary.
  - Tần suất tiếng Anh lấy mức cao hơn giữa nguồn đó và wordfreq (CC BY-SA 4.0), cộng thêm `engine/tests/english_extra.txt`.
  - Tạo lại bằng `engine/tests/gen_autocorrect_data.py`.
  - Cặp từ tiếng Anh: câu tiếng Anh của Tatoeba (CC BY 2.0 FR). Bản hiện tại dựng từ 2,03 triệu câu (121/122 khối nén của bản export; khối hỏng bị bỏ).
- **Tốc độ:** khoảng 0,3–0,4 ms mỗi lần hết từ (lần đầu khoảng 1 ms vì phải nạp dữ liệu).
- **Đo đạc:** `engine/tests/bench/` (so với Vikey). Kết quả: `engine/tests/bench/README.md`.
  - Có lỗi trượt thì sửa được khoảng 45% số từ gõ trượt, nhiều hơn Vikey kèm TouchModel của iOS. App macOS của Vikey không sửa được (khoảng 1%).
  - Bộ chat: hơn Vikey ở mọi cột. Bộ synthetic: ngang Vikey + TouchModel (kém 0,01–0,02%), từ tiếng Anh vẫn kém 0,05%.
- **Test:**
  - `tests/golden/rules.tsv` (spec `defaults`);
  - `common_syllables_with_defaults`: mọi âm tiết có tần suất từ 1 phần triệu trở lên đều ra đúng. Ngoại lệ ghi trong `tests/golden/english-wins.tsv`;
  - property test với mọi tổ hợp tuỳ chọn;
  - differential set `smart`.
- **Chưa làm:**
  - bigram tiếng Việt (chưa có nguồn câu tiếng Việt đủ lớn với giấy phép rõ ràng);
  - từ có trong hai thứ tiếng đứng sau một từ tiếng Việt (`có beer` → bể) vẫn ra tiếng Việt.

## 0. Engine cũ đang làm gì (mốc so sánh)

- Kiểm tra chính tả trong lúc gõ (`checkSpelling` → `tempDisableKey`): âm tiết không hợp lệ thì ngừng bỏ dấu.
- Hết từ mà âm tiết không hợp lệ thì trả lại phím gốc (`checkRestoreIfWrongSpelling`, `Engine.cpp:1204`, gọi ở `:1339`, `:1396`). Nhờ vậy `user`, `review`, `deploy` đã ổn.
- Vấn đề tiếng Anh còn lại **chỉ** là những từ gõ ra một âm tiết tiếng Việt hợp lệ.

Mọi chỉ số dưới đây là chênh lệch so với engine cũ, đo bằng differential test (mục 5).

## 1. Ba loại lỗi

| Loại | Ví dụ | Xử lý ở đâu | Mặc định |
|---|---|---|---|
| **A. Chỉ có một cách sửa** | `tiengs`→tiếng, `nguwoif`→người, `uow`/`uwo`, dấu gõ trước phụ âm cuối, thứ tự phím khác nhau | Ngay trong parser Telex, từng phím | **Bật** |
| **B. Nhiều cách sửa** | `tuongf`→tuồng/tường, `lons`→lốn/lớn | Khi bấm space, chọn bằng bigram âm tiết | Tắt (Beta) |
| **C. Gõ trượt phím kề** | `nguoo` thay vì `nguoi` | Chỉ gợi ý, không bao giờ tự sửa | Chưa làm |

Loại A làm ngay lúc gõ nên không nhấp nháy, không phải xoá rồi gõ lại, không cần hoàn tác. Với người dùng nó chỉ là "Telex dễ tính hơn", không phải autocorrect.

Bỏ khỏi phạm vi: lỗi vùng miền (d/gi, s/x, n/l). Đó là lỗi chính tả, không phải lỗi gõ phím.

## 2. Bảng va chạm Anh–Việt (collision atlas)

Không gian đầu vào là hữu hạn nên **kiểm tra hết**, không ước lượng thống kê.

- Ước tính sơ bộ (mô hình Telex đơn giản hoá, cần đo lại bằng engine thật): khoảng 214 trong 10k từ tiếng Anh phổ biến nhất gõ ra một âm tiết Việt *khác* hợp lệ, 15 từ trong top 100: `of→ò, is→í, if→ì, this→thí, has→há, now→nơ, how→hơ, her→hẻ, list→lít, most→mót, car→cả, max→mã, mix→mĩ, tax→tã`. Khoảng 353 từ khác (`the, can, to, do, me`) ra y hệt nên không cần quyết định gì.
- Mỗi luật "dễ tính" mới tạo va chạm mới. Ví dụ luật tự thêm mũ: ~1.400 mẫu phím có một kết quả duy nhất, ~160 mơ hồ, và làm hỏng `use→uế`, `says→sấy`, `sue→suê` (hôm nay vẫn đúng). Vì vậy **mỗi luật phải kèm báo cáo va chạm** trước khi merge.

**Thứ tự quyết định khi hết từ:**
1. Là tiếng Việt hợp lệ như đã gõ → giữ.
2. Phím gốc là một từ tiếng Anh → giữ phím gốc.
3. Có bản sửa tiếng Việt (loại A, hoặc B nếu bật) → dùng bản sửa.
4. Còn lại → trả phím gốc (như engine cũ).

**Mặc định cho từ va chạm:** giữ tiếng Việt (`max→mã`, `car→cả` là đúng hợp đồng Telex). Chỉ một danh sách nhỏ được chọn tay mặc định giữ tiếng Anh (`of, if, is, this`…). Phần còn lại học theo người dùng (mục 4).

**Hai bộ âm tiết:**
- *Bộ rộng*, sinh từ luật (phụ âm đầu × vần × dấu): dùng để "hợp lệ như đã gõ → không đụng". Ví dụ `them` hợp lệ theo luật dù hiếm, không được sửa thành `thêm`.
- *Bộ hẹp*, đã kiểm chứng + có tần suất: chỉ những âm tiết này mới được làm **đích sửa**. Tránh sửa ra rác kiểu `pốt`, `plây`.

## 3. Cơ chế trong bộ gõ

**Ranh giới từ.** Event tap không thấy con trỏ, nên chỉ sửa từ được gõ liền mạch trong phiên hiện tại.
- Reset phiên khi: click chuột (đã có), phím mũi tên, ⌘A, đổi focus, đổi app, Tab.
- Định nghĩa rõ "phím gốc" sau khi xoá giữa từ, và khi engine khôi phục từ trước (`_typingStates`, `Engine.cpp:435`).

**Kích hoạt (loại B):** chỉ phím space. Không dùng `. / @ : _ -` (có trong `file.txt`, URL, email, tên biến). Enter và Tab không bao giờ sửa.

**Không bao giờ đụng vào:**
- từ không có phím Telex nào (`bank`, `deploy`),
- từ 3 phím trở xuống,
- teencode/viết tắt (`ko, dc, ntn, vs, ok`),
- TOÀN CHỮ HOA, từ viết hoa giữa câu (`Nguyen`, `Hieu`),
- từ có chữ số hoặc ký hiệu,
- địa danh/từ mượn (`Đắk Lắk`, `Pleiku`),
- mọi thứ trong terminal và IDE (mặc định).

**Chỉ xét từ bắt đầu sau** khoảng trắng, Enter, Tab, click, `(` hoặc dấu nháy. Từ đứng sau `. _ - /` không bao giờ bị đụng (`obj.dir`, `my_var`, `image.gif`). Lấy từ Vikey (D6).

**Hoàn tác (loại B), ⌫ hai bước** như Vikey D61: ⌫ thứ nhất chỉ xoá dấu cách/dấu câu đã kết thúc từ, ⌫ thứ hai trả lại đúng như đã gõ và **ghim** từ đó để lần space sau không sửa lại. Vikey đo được: hoàn tác một bước gây 269 lần phải sửa tay trên 3.502 trường hợp, hai bước chỉ 12. Cái giá (Vikey chưa giải quyết): muốn xoá chữ cuối của từ vừa được sửa thì ⌫ thứ hai lại thành hoàn tác.

**Sau ⌫ giữa từ:** dựng lại chuỗi phím từ chữ đang hiển thị (Vikey D50, `asResyncStates`). Engine cũ gõ "có" rồi ⌫ ra "coo".

**Gửi chữ.** Sửa ở loại B = nuốt space, xoá N ký tự, gõ lại, thêm space: cùng đường với `vRestore`/macro hiện tại, dễ đụng autocomplete trình duyệt, tự đóng ngoặc của IDE, gợi ý inline của macOS, Google Docs. Cần **ma trận test theo app** (10 app chính) trước khi bật B ở app nào.

**Callback của tap** không được có I/O: không SQLite, không `NSSpellChecker`, không ghi file. Ghi dữ liệu học ở thread khác.

**Hiển thị.** Bộ gõ dạng event tap không có marked text nên không gạch chân được trong app. Phản hồi nằm ngoài: biểu tượng thanh menu nháy nhẹ, và trong menu có dòng "Vừa sửa: tiéng → tiếng · Hoàn tác".

## 4. Tự học

Chỉ học từ tín hiệu rõ ràng, nhớ theo **từng chuỗi phím chính xác**, không cập nhật trọng số dùng chung.

| Tín hiệu | Ý nghĩa |
|---|---|
| **Gõ đúp phím dấu** (`off`→of, `iss`→is) | Nhãn rõ nhất: "tôi muốn phím gốc". Tín hiệu chính cho bảng va chạm. Sau k lần, chuỗi phím đó mặc định giữ tiếng Anh. Có cách quay lại tiếng Việt. |
| Hoàn tác **rồi gõ lại đúng chuỗi phím đó** | Từ chối mạnh. Cần 2 lần mới đổi hành vi. |
| Giữ bản sửa | **Không** dùng để tăng độ mạnh tay (người ta không đọc lại; sẽ khiến engine ngày càng liều). |

**Lưu trữ:**
- Map trong RAM + một file phẳng ghi nguyên tử, ngoài thread của tap. Không SQLite (nặng, thêm dependency cho phần chia sẻ với Windows).
- Dạng rõ (không băm: tiếng Việt chỉ ~7k âm tiết, băm dò ngược trong mili giây và chặn cả UI "đã học gì"). Quyền 0600, loại khỏi Time Machine/iCloud, giới hạn số dòng, LRU, giảm dần theo thời gian.
- **Từ vựng đóng:** chỉ lưu nếu lựa chọn nằm trong từ điển Việt hoặc Anh. Không lưu gì trong terminal, không lưu token có số/ký hiệu (tránh lưu mật khẩu, token ssh khi Secure Input không bật).
- **Không lưu cặp từ liên tiếp** của người dùng (ghép lại được thành câu, tên người).
- Danh sách hiện trong Cài đặt ("`of` giữ tiếng Anh"), sửa/xoá được, có "Quên tất cả".

**Khởi đầu (cold start):** đi kèm bảng va chạm với mặc định, danh sách thuật ngữ IT, mặc định theo loại app.

## 5. Đánh giá

**Kiểm tra toàn bộ** (checked vào `core/tests`):
- mọi từ tiếng Anh (~100k + thuật ngữ IT + tên biến từ code thật) qua engine,
- mọi âm tiết tiếng Việt × mọi thứ tự gõ,
- mọi chuỗi lệch 1 phím của mọi âm tiết (~2 triệu).
Kết quả là một bảng va chạm/nhầm lẫn; mọi thay đổi luật phải cho diff của bảng này.

**Dữ liệu thật** (lỗi giả lập tự sinh rồi tự chấm là vòng vo, chỉ dùng để test đường ống):
1. Bản dev ghi log phím trên máy bạn (opt-in) trong 2–4 tuần, rút ra cặp "gõ X, xoá, gõ Y, giữ".
2. Một trang chép lại câu Vi-lish (dựa trên ô gõ thử trong `redesign/index.html`) cho 15–20 người.
3. Các từ gây khó chịu từ issue của OpenKey/Unikey/EVKey.

**Điều kiện ship:**

| Chỉ số | Ngưỡng |
|---|---|
| Từ tiếng Anh/code bị hỏng mà engine cũ để yên (toàn bộ) | 0 |
| Độ chính xác của sửa tự động trên log thật | ≥ 99,5% |
| Sửa nhầm trên 10k từ gõ | ≤ 1 |
| Recall | Chỉ báo cáo; 30–40% đã là thắng |
| Tỉ lệ hoàn tác khi dùng thật | < 2% số lần sửa |
| Gửi chữ thành công theo app (ma trận 10 app) | 100% với loại A; B có danh sách loại trừ |
| Thử đầu độc: 3 tín hiệu sai ngẫu nhiên | Không đổi quyết định nào ngoài 3 chuỗi phím đó |

## 5b. Học gì từ engine Vikey

Vikey là fork OpenKey (GPL-3.0) đã đi rất xa đúng bài toán này, nhưng toàn bộ thiết kế xoay quanh **tự chuyển chế độ gõ**. Lấy phần kiểm tra từ, bộ test và các fix Enter/⌫; bỏ phần nhìn lùi/nhìn tới và chuyển chế độ.

**Lấy nguyên:**
- Enter không bao giờ đổi từ trước nó, kể cả trả phím gốc (D62; engine cũ vẫn trả phím ở Enter, `Engine.cpp:1335`).
- Dựng lại chuỗi phím sau ⌫ (D50), ⌫ hai bước (D61), chặn tên biến/đường dẫn (D6).
- Khoá chuẩn hoá của từ: â→aa, ơ→ow, đ→dd, dấu ở cuối (trường → `truwowngf`), nên mọi thứ tự gõ ra cùng khoá. Đây đúng là thứ cần cho loại A.
- Bộ test: `rules.tsv` (231 ca, 40 nhóm, mỗi ca gắn với một quyết định; ký hiệu phím `<` = ⌫, `|` = Enter, `{}` = ←→, `@` = click), `reported.tsv` (lỗi người dùng báo, ghi đúng phím đã gõ), `decisions.py` (quyết định nào không có test thì CI fail), golden `telex_vn_mode.tsv` (11.092 dòng: mọi âm tiết × 3 vị trí gõ dấu), cổng tốc độ < 1 µs/phím, scorecard so với nhánh gốc trên mỗi PR.
- Bất biến của `rtsim`: không phím nào được làm đổi chữ nằm trước một lần di chuyển con trỏ hoặc click.

**Điều chỉnh rồi dùng:**
- Lõi quyết định trả phím gốc: chỉ trả khi không phải âm tiết Việt, hoặc từ Việt hiếm (< ~10 lần/triệu) và từ Anh phổ biến hơn ≥ 10 lần. Từ Việt phổ biến không bao giờ bị đè (`car`→cả, `this`→thí vẫn giữ). Dùng làm điểm khởi đầu cho thứ tự quyết định ở mục 2, nhưng giữ chế độ tiếng Việt.
- Chặn lỗi gõ (D9): từ một âm tiết có â ê ô ă ơ ư đ là lỗi gõ tiếng Việt, không phải tiếng Anh.
- Từ viết tắt (≥ 2 chữ hoa), dấu nháy (`doesn't` xét gốc `does`), danh sách teencode 193 từ (ViSoLex, MIT) để "zero" không thành "zẻo".
- Gõ đúp phím dấu (D19): màn hình hiện kết quả Telex bình thường, hết từ mới tra từ điển ("mixx" → mix). Đây chính là tín hiệu học ở mục 4.
- Danh sách tiếng Anh (41k từ, FrequencyWords/OpenSubtitles, **CC BY-SA 4.0** → phải ghi nguồn) + 18k dạng biến tố từ SCOWL + danh sách thuật ngữ code và chat. Nên tự build lại bằng script của họ.
- Cách chia dữ liệu (D29): chỉnh tham số trên một nửa, nửa còn lại khoá để báo cáo.
- Bài học D22: tỉ lệ tần suất tốt hơn dùng từ bên cạnh làm tín hiệu chính; ngữ cảnh làm kết quả tệ đi. → Loại B phải chứng minh bigram có ích trên bộ khoá trước khi ship.

**Không lấy** (phụ thuộc chuyển chế độ hoặc dữ liệu riêng):
- Chuyển từ chế độ Anh sang Việt, nhìn lùi sửa 1–2 từ trước (`thí makes` → `this makes`), tạm dừng sau khi chuyển tay, các chỉ số "chuyển sai".
- Bảng bigram (4,6 MB) và 13k "từ không đụng": build từ dữ liệu crawl riêng, không tái tạo được.
- Vá từng từ bằng tay làm chiến lược chính (D40/D48 cho thấy đuôi dài vô tận).

Cảnh báo: chính Vikey cũng để `car`/`this` thành cả/thí khi đứng một mình. Không có ngữ cảnh thì chỉ lớp học theo người dùng (mục 4) cứu được các từ này.

## 6. Model AI và MLX

- Phần cứng đích: chỉ Mac chip Apple (M1 trở lên). Tính năng AI nào cũng được giả định chạy trên chip M (Neural Engine, Apple Foundation Models / Core ML), không cần đường lùi cho Mac Intel.
- Không seq2seq, không MLX/LoRA trong app, không `NSSpellChecker`. Model lớn cũng không dùng để kiểm nhãn.
- Loại B dùng **bigram âm tiết** đã cắt gọn (1–3 MB).
- Chỉ khi từ điển không đủ để phân biệt "tiếng Việt gõ hỏng hay từ nước ngoài": thử một bộ chấm điểm logistic trên n-gram ký tự 1–4 đã băm, ~100 KB, vài chục micro giây, viết tay bằng Rust, không cần runtime suy luận. Model dưới 1M tham số train vài phút trên CPU, nên MLX không mang lại gì ở đây.

## 7. Thứ tự làm (MVP)

| Bước | Nội dung | Ra mắt dạng |
|---|---|---|
| **M0** | Differential test + bảng va chạm chạy trên engine cũ; dựng bộ test theo định dạng `rules.tsv`/golden của Vikey; sửa D62 (Enter) và D50 (⌫) ngay trên engine cũ | Chỉ test + 2 fix nhỏ |
| **M1** | Parser Telex dễ tính (loại A) + thứ tự quyết định + danh sách không đụng. Không LM, không học. | Bật mặc định |
| **M2** | Nhớ theo chuỗi phím từ gõ đúp dấu và hoàn tác; danh sách trong Cài đặt | Bật mặc định |
| **M3** | Loại B khi space, bigram LM, ⌫ hoàn tác, phản hồi trên thanh menu | Beta, tự bật |
| Sau | Gợi ý loại C; bộ chấm điểm n-gram ký tự | Chỉ khi dữ liệu cho thấy cần |

M0 làm được ngay trên engine C++ cũ, trước khi viết engine Rust; sau đó cùng bộ test này dùng để kiểm engine Rust.
