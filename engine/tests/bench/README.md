# Benchmark tự sửa lỗi: OpenTelex và Vikey

So OpenTelex với [Vikey](https://github.com/tonyminibot/Vikey) trên chính bộ văn bản Việt–Anh lẫn lộn của Vikey.
Vikey là GPL-3.0 và **không** nằm trong repo này. Muốn chạy thì tự clone Vikey về một thư mục riêng rồi trỏ script vào đó.

```sh
git clone https://github.com/tonyminibot/Vikey /path/to/vikey
engine/tests/bench/compare.sh /path/to/vikey            # mặc định: các tuỳ chọn mặc định của app
engine/tests/bench/compare.sh /path/to/vikey noenglish  # tuỳ chọn khác của examples/bench.rs
```

Kết quả nằm trong `build/bench/`.

## Cách đo

- `prep.py` (viết riêng, không lấy code của Vikey) biến văn bản thành chuỗi phím Telex, theo cùng mô hình gõ mà simulator của Vikey dùng:
  - vị trí dấu: 60% gõ dấu cuối từ, 25% sau nguyên âm, 15% ngay sau nguyên âm mang dấu;
  - `ươ` gõ là `uwow` hoặc `uow`.
- Thêm lỗi trượt vào 0%, 3% hoặc 10% số từ tiếng Việt, mỗi từ một lỗi: 60% gõ nhầm phím kề, 20% sót phím, 20% gõ đúp phím.
- Cả hai engine nhận cùng một chuỗi phím:
  - **vikey**: Vikey chạy như app macOS (bật tự chuyển, mặc định của nó), qua simulator của chính nó (`sim --lazy`);
  - **vikey+touch**: như trên, thêm bộ tự sửa của bản iOS (TouchModel) trên từng từ. Đây là cấu hình sửa lỗi gõ tốt nhất của Vikey;
  - **opentelex**: `examples/bench.rs` với mặc định của app (tự sửa lỗi, giữ từ tiếng Anh, restore khi sai chính tả).
- `score.py` chấm theo từ người viết định gõ, không phân biệt kiểu đặt dấu (hóa = hoá), theo ba nhóm:
  - **vi clean**: từ tiếng Việt gõ đúng;
  - **vi slip**: từ tiếng Việt có lỗi trượt;
  - **english**: từ không phải tiếng Việt.

## Kết quả (2026-11-21)

Tỉ lệ từ ra đúng.

| Bộ, lỗi trượt | Engine | Tất cả | vi clean | vi slip | english |
|---|---|---|---|---|---|
| chat, 0% | Vikey | 99.80% | 99.84% | – | 99.75% |
| | Vikey + touch | 99.78% | 99.84% | – | 99.70% |
| | OpenTelex | **99.85%** | **99.84%** | – | **99.87%** |
| chat, 3% | Vikey | 98.08% | 99.85% | 0.56% | 99.75% |
| | Vikey + touch | 98.79% | 99.85% | 42.50% | 99.70% |
| | OpenTelex | **98.89%** | 99.85% | **44.17%** | **99.87%** |
| chat, 10% | Vikey | 94.32% | 99.80% | 0.70% | 99.76% |
| | Vikey + touch | 96.79% | 99.83% | 45.65% | 99.71% |
| | OpenTelex | **96.99%** | **99.86%** | **47.67%** | **99.87%** |
| synthetic, 0% | Vikey | **99.91%** | **99.92%** | – | **99.90%** |
| | Vikey + touch | 99.90% | **99.92%** | – | 99.89% |
| | OpenTelex | 99.89% | 99.89% | – | 99.88% |
| synthetic, 3% | Vikey | 98.46% | **99.91%** | 0.95% | **99.90%** |
| | Vikey + touch | **99.05%** | 99.90% | 41.52% | 99.89% |
| | OpenTelex | 99.04% | 99.89% | **42.07%** | 99.88% |
| synthetic, 10% | Vikey | 94.89% | 99.90% | 1.09% | **99.90%** |
| | Vikey + touch | **97.09%** | **99.91%** | 44.44% | 99.89% |
| | OpenTelex | **97.09%** | 99.88% | **44.87%** | 99.88% |

Đọc bảng:

- Bộ chat: OpenTelex hơn cả hai cấu hình Vikey ở mọi cột, kể cả từ tiếng Anh.
- Bộ synthetic: sửa được nhiều lỗi trượt hơn. Tổng thì ngang Vikey + TouchModel (bằng ở 10%, kém 0,01% ở 3%), từ tiếng Anh vẫn kém 0,01–0,02%:
  - Còn lại chủ yếu là từ có trong cả hai ngôn ngữ đứng sau một từ tiếng Việt (`có beer` → bể, `với theme` → thêm).
  - Gõ ⌫⌫ ngay sau từ thì lấy lại đúng phím đã gõ. Làm vậy hai lần thì máy nhớ và để nguyên từ đó (xem phần "Học thói quen").
- Những gì đã giúp từ tiếng Anh:
  - Lấy tần suất cao hơn giữa phụ đề và `wordfreq`.
  - Trừ điểm cách gõ không giống người Việt: dấu thanh không đặt cuối (`list` → lít), mũ đặt muộn (`meme` → mêm).
  - Giữ nguyên chữ viết tắt in hoa (`UX`, `ROAS`).
  - Cặp từ tiếng Anh hay đi liền nhau (`Did you`, `a car`, `has been`), từ câu tiếng Anh của Tatoeba (`tests/gen_pairs.py`): +0,01–0,03% từ tiếng Anh, tiếng Việt không đổi.
  - Mô hình n-gram ký tự nhỏ (`tests/train_lang_model.py`, 16 KB) phân biệt phím của từ Việt với từ nước ngoài: `jira`, `infra` không bị autocorrect; `Sapa`, `Momo` giữ nguyên.
- Ghi chú về cách tinh chỉnh:
  - Tham số được tinh chỉnh trên chính hai bộ này. Danh sách `tests/english_extra.txt` cố ý **không** chứa các từ lấy ra từ lỗi của benchmark.
  - Cả hai engine được đo trên cùng một bộ văn bản. Vikey cũng được tinh chỉnh trên chính bộ của nó.
- Phần học thói quen gần như không ảnh hưởng số liệu ở bảng này (benchmark không bấm ⌫). Phần học được đo riêng ở dưới.

## Học thói quen (`examples/learnsim.rs`)

Một người giả lập (`prep.py --person`, bộ synthetic) có 40 lỗi trượt quen tay ở 40 từ hay gặp nhất, mỗi lỗi lặp 7/10 lần (luôn đúng một kiểu, như `khoong` → `khogn`), và đặt dấu thanh ngay sau nguyên âm 4/5 lần. Thấy từ ra sai thì người đó sửa như người thật: ⌫⌫, chưa đúng thì xoá và gõ lại không trượt. Đếm số từ ra sai **ngay lần đầu**:

| | Lỗi quen tay | Tiếng Việt khác | Tiếng Anh |
|---|---|---|---|
| Không học | 5006 / 10067 (49,7%) | 54 / 33121 | 98 / 43850 |
| Có học | 3289 / 10067 (32,7%) | 52 / 33121 | 97 / 43850 |

- Bật học không làm sai thêm từ nào: cả tiếng Việt khác lẫn tiếng Anh đều ít lỗi hơn khi tắt học.
- Gần như mọi lỗi quen tay còn sót đều gõ ra một từ thật khác (`vij` cho bị, mà `vij` cũng là vị). Lỗi nào không ra từ thật thì autocorrect đã sửa sẵn. Loại lỗi gõ ra từ thật chỉ được sửa **sau đúng từ đứng trước** đã sửa ít nhất hai lần (`đã vij` → đã bị). `mùi vij` vẫn là mùi vị. Mỗi lần người đó giữ nguyên từ thật sau từ đó thì việc sửa ở đó cần thêm ba lần nữa mới bật lại.
- Bản trước sửa mọi chỗ (lỗi quen tay chỉ còn 3,3%), nhưng thỉnh thoảng biến một từ người đó thật sự muốn thành từ khác (khoảng 20 lần `vị` ra bị). Bản này bỏ cách đó: không được đổi một từ thật thành một từ khác.
- Chạy: `python3 tests/bench/prep.py corpus.txt --person > person.units`, rồi `cargo run --release --example learnsim [nolearn] < person.units`.

## Kiểm chứng

- **Chạy Vikey đúng cách:** trên cả hai bộ ở 0% lỗi trượt, output Vikey mà `compare.sh` thu được giống **từng dòng** (0 dòng khác) với output Vikey tự lưu trong repo của nó (`Tools/autoswitch/rules/golden/*_lazy.tsv`). Chấm hai bản đó bằng `score.py` ra cùng một con số.
- **Bộ chấm điểm:** output hoàn hảo (đúng từ định gõ) được 100%. Để nguyên phím đã gõ thì tiếng Việt được 0%, tiếng Anh 100%.
- **Không phụ thuộc may rủi:** với seed 42 (mặc định), 7 và 2026 thì thứ hạng không đổi.
  - Bộ chat 10% lỗi trượt: OpenTelex 96.93–97.16%, Vikey + touch 96.79–97.01%.
  - Bộ synthetic 10% lỗi trượt: OpenTelex 97.08–97.17%, Vikey + touch 97.09–97.20%.
- **Giới hạn:**
  - Không có bộ văn bản để riêng: tham số được chỉnh trên chính hai bộ này. Phần dành để test của Vikey không công khai.
  - Bộ synthetic do tác giả Vikey tạo bằng AI, nên chưa chắc giống cách người thật gõ.

Các tuỳ chọn hữu ích của `examples/bench.rs`: `norestore`, `noautocorrect`, `noenglish`, `nolearn`, và `pN=V` để đổi tham số `correct::PARAMS` (đơn vị 1/100) khi tinh chỉnh.

## The slip evaluation (no download)

`cargo run --release --example eval` types the sentences of `tests/eval/vi.txt` with one slip
per word (extra, doubled, missing, swapped or neighbour key, tone key early, a mark missing
or extra) and prints how many were fixed, left, or made into another word, by kind; then what
must not change: the same sentences typed right, names, English, code, shorthand and foreign
words (`tests/eval/*.txt`); then the time per word end. `--show KIND` lists the failures of
one kind. `tests/eval.rs` holds the floors (`cargo test --release --test eval`).
