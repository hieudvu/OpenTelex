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
| | OpenTelex | **99.85%** | **99.85%** | – | **99.84%** |
| chat, 3% | Vikey | 98.08% | 99.85% | 0.56% | 99.75% |
| | Vikey + touch | 98.79% | 99.85% | 42.50% | 99.70% |
| | OpenTelex | **98.88%** | 99.85% | **44.44%** | **99.84%** |
| chat, 10% | Vikey | 94.32% | 99.80% | 0.70% | 99.76% |
| | Vikey + touch | 96.79% | 99.83% | 45.65% | 99.71% |
| | OpenTelex | **96.98%** | **99.86%** | **47.76%** | **99.84%** |
| synthetic, 0% | Vikey | **99.91%** | **99.92%** | – | **99.90%** |
| | Vikey + touch | 99.90% | **99.92%** | – | 99.89% |
| | OpenTelex | 99.87% | 99.90% | – | 99.84% |
| synthetic, 3% | Vikey | 98.46% | **99.91%** | 0.95% | **99.90%** |
| | Vikey + touch | **99.05%** | 99.90% | 41.52% | 99.89% |
| | OpenTelex | 99.03% | 99.90% | **42.30%** | 99.84% |
| synthetic, 10% | Vikey | 94.89% | 99.90% | 1.09% | **99.90%** |
| | Vikey + touch | **97.09%** | **99.91%** | 44.44% | 99.89% |
| | OpenTelex | 97.08% | 99.89% | **44.94%** | 99.84% |

Đọc bảng:

- Bộ chat: OpenTelex hơn cả hai cấu hình Vikey ở mọi cột, kể cả từ tiếng Anh.
- Bộ synthetic: sửa được nhiều lỗi trượt hơn. Tổng thì ngang Vikey + TouchModel (kém 0,01–0,02%), vì từ tiếng Anh vẫn kém 0,05%:
  - Chủ yếu là những từ có trong cả hai ngôn ngữ, như `Did` → Đi đầu câu, `car` → cả, `These` → Thể. Phần này cần thống kê cặp từ (bigram).
  - Gõ ⌫⌫ ngay sau từ thì lấy lại đúng phím đã gõ. Làm vậy hai lần thì máy nhớ và để nguyên từ đó (xem phần "Học thói quen").
- Những gì đã giúp từ tiếng Anh:
  - Lấy tần suất cao hơn giữa phụ đề và `wordfreq`.
  - Trừ điểm cách gõ không giống người Việt: dấu thanh không đặt cuối (`list` → lít), mũ đặt muộn (`meme` → mêm).
  - Giữ nguyên chữ viết tắt in hoa (`UX`, `ROAS`).
- Ghi chú về cách tinh chỉnh:
  - Tham số được tinh chỉnh trên chính hai bộ này. Danh sách `tests/english_extra.txt` cố ý **không** chứa các từ lấy ra từ lỗi của benchmark.
  - Cả hai engine được đo trên cùng một bộ văn bản. Vikey cũng được tinh chỉnh trên chính bộ của nó.
- Phần học thói quen không ảnh hưởng số liệu: benchmark không bấm ⌫.

## Kiểm chứng

- **Chạy Vikey đúng cách:** trên cả hai bộ ở 0% lỗi trượt, output Vikey mà `compare.sh` thu được giống **từng dòng** (0 dòng khác) với output Vikey tự lưu trong repo của nó (`Tools/autoswitch/rules/golden/*_lazy.tsv`). Chấm hai bản đó bằng `score.py` ra cùng một con số.
- **Bộ chấm điểm:** output hoàn hảo (đúng từ định gõ) được 100%. Để nguyên phím đã gõ thì tiếng Việt được 0%, tiếng Anh 100%.
- **Không phụ thuộc may rủi:** với seed 42 (mặc định), 7 và 2026 thì thứ hạng không đổi.
  - Bộ chat 10% lỗi trượt: OpenTelex 96.93–97.16%, Vikey + touch 96.79–97.01%.
  - Bộ synthetic 10% lỗi trượt: OpenTelex 97.08–97.17%, Vikey + touch 97.09–97.20%.
- **Giới hạn:**
  - Không có bộ văn bản để riêng: tham số được chỉnh trên chính hai bộ này. Phần dành để test của Vikey không công khai.
  - Bộ synthetic do tác giả Vikey tạo bằng AI, nên chưa chắc giống cách người thật gõ.

Các tuỳ chọn hữu ích của `examples/bench.rs`: `norestore`, `noautocorrect`, `noenglish`, và `pN=V` để đổi tham số `correct::PARAMS` (đơn vị 1/100) khi tinh chỉnh.
