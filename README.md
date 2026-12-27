# <picture><source media="(prefers-color-scheme: dark)" srcset="site/assets/brand/invora-white.svg"><img src="site/assets/brand/invora.svg" width="42" alt=""></picture> Invora Print Studio

**Tiếng Việt** · [English](README.en.md) · [Trang giới thiệu](https://devbaoo.github.io/invora-print-studio/) · [Các bản phát hành](https://github.com/devbaoo/invora-print-studio/releases)

Chọn đường cắt trên mô hình 3D, kiểm tra từng cặp chốt và lỗ, rồi tính lại thông số in và chi phí theo cách xếp các phần lên bàn. Invora chuẩn bị mẫu cho **Creality SPARKX i7** và tạo preset cho **Creality Print 7.3**. Bạn vẫn dùng trình cắt lớp để kiểm tra và in.

**[Tải Invora cho Windows x64](https://github.com/devbaoo/invora-print-studio/releases/latest/download/invora-print-studio.exe)** · [Ghi chú bản mới nhất](https://github.com/devbaoo/invora-print-studio/releases/latest)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/assets/studio/edit-dark.webp">
  <img src="site/assets/studio/edit-light.webp" alt="Invora hiển thị năm đường cắt gợi ý ở gốc cổ, hai vai và hai hông của tượng Vegeta.">
</picture>

## Bắt đầu trên Windows

1. Lưu `invora-print-studio.exe` vào thư mục bạn có quyền ghi rồi mở tệp. Nếu máy chưa có [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/), hãy cài thành phần này trước.
2. Kéo tệp **3MF, STL hoặc OBJ** vào cửa sổ. Dùng 3MF nếu muốn tạo preset ngay từ mẫu gốc. Với STL hoặc OBJ, bạn có thể tách mô hình rồi phân tích các phần.
3. Mở **Phân tích** để kiểm tra kích thước và biên hở. Cấu hình tham chiếu dùng đầu phun **0,4 mm**, vùng in **260 × 260 × 255 mm**. Nếu dùng 3MF và không cần tách, chuyển thẳng sang **Preset**.

Giao diện có tiếng Việt, tiếng Anh và hai chế độ sáng, tối. Invora xử lý mô hình trên máy. Ứng dụng dùng mạng để kiểm tra phiên bản khi mở và tải bản cập nhật khi bạn yêu cầu.

## Từ một bức tượng đến bảy phần

**Chọn đường cắt.** Với tượng đứng liền khối, vào **Cắt khớp → Gợi ý tự động**. Trên mẫu Vegeta cao 249 mm, Invora gợi ý năm đường như ảnh trên. Kéo từng điểm để chỉnh.

1. Chọn **Vẽ đường**. Kéo một nét ngang mặt trước thắt lưng, rồi chọn **Thêm đường cắt** để Invora tìm phần còn lại của vòng eo.
2. Nếu muốn tự đặt đường cắt, thay vì kéo một nét, hãy đặt từ 4 đến 128 điểm quanh eo. Kéo chuột phải để xoay tượng và đặt điểm ở mặt sau. Bấm lại điểm đầu để khép vòng, rồi chọn **Thêm đường cắt**.
3. Kiểm tra các đường đang bật. Biểu tượng con mắt chỉ ẩn đường. Bỏ chọn **Dùng đường này** để loại đường đó khỏi lần cắt.

**Xem trước.** Bật **Xếp lên bàn in khi xuất** nếu muốn tính theo bố trí trên bàn. Chọn **Xem trước 7 phần** rồi chuyển giữa **Ghép lại** và **Tách rời**. Trong ví dụ này, đường eo tách thân trên khỏi thân dưới. Lỗ nhận chốt ở cổ và hai vai vẫn nằm trên thân trên.

<p align="center">
  <img src="site/assets/studio/seven.webp" width="320" alt="Bảy phần tách rời: đầu liền cổ, thân trên, thân dưới, hai tay và hai chân.">
</p>

*Ảnh dựng từ hình học đã xuất, không phải ảnh bản in. Mẫu Vegeta không đi kèm ứng dụng.*

**Kiểm tra sáu khớp.** Chọn một cặp trong **Khớp nối → Xem chốt và lỗ**. Với đường cắt theo bề mặt, bạn có thể dùng chốt khóa chống xoay hoặc chốt côn. Ở khớp eo của mẫu này, chốt khóa dài **6,95 mm**, lỗ sâu **7,20 mm**, độ hở **0,20 mm mỗi bên**. Lắp thân trên trước đầu và hai tay theo thứ tự Invora tính cho mẫu này.

![Hai mặt của khớp cổ trong lần xem trước sáu phần, trước khi thêm đường eo.](site/assets/studio/joint.webp)

*Ảnh ứng dụng: kiểm tra khớp cổ trên bản sáu phần, chưa có đường eo.*

Nếu một đường làm hỏng khớp cũ, để lại thành quá mỏng hoặc cản đường lắp, hãy sửa đường được đánh dấu rồi xem trước lại. Kiểm tra hình học không thay thế việc in thử để đánh giá độ khít và độ bền.

## Chọn preset và tính chi phí

Chọn **Phân tích các phần** ngay trong bản xem trước. Không cần xuất rồi mở lại. Trong **Preset** hoặc **Chi phí**, đổi giữa **Mẫu gốc** và **Sau khi tách** để so sánh. Khung 3D vẫn hiển thị bản lắp, ngay cả khi Invora tính theo bố trí khi xuất.

- **Preset:** chọn nhựa và độ dày lớp. **Đã áp dụng** liệt kê thông số Invora đã đặt. **Bạn cần kiểm tra** nêu những việc còn lại, như xem hướng lớp quanh chốt hoặc kiểm tra quạt làm mát. Khuyến nghị về quạt không phải số đo trên máy in.
- **Chi phí:** nhập giá nhựa, số lượng, công suất và giá điện để ước tính tiền nhựa và điện bằng VND. Kết quả sau tách dựa trên hình học mới, không lấy thời gian cắt lớp của mẫu gốc.
- **Xuất và in:** xuất các phần dưới dạng 3MF hoặc STL. **Xuất .json** chỉ lưu preset Process. Nếu đã cài Creality Print 7.3, chọn **Kèm preset nhựa dễ tháo support** khi **Cài vào Creality Print** để thêm preset nhựa Easy-Peel. Khởi động lại Creality Print, chọn các preset và kiểm tra hướng in, vùng tiếp xúc bàn, brim và support sau khi cắt lớp.

<details>
<summary>Xem bàn in, preset và chi phí khi mở lại tệp 3MF bảy phần</summary>

![Bảy phần trên bàn in sau khi mở lại tệp đã xuất.](site/assets/studio/plate.webp)

![Preset tách riêng thông số đã áp dụng và những mục cần kiểm tra.](site/assets/studio/preset.webp)

![Ước tính chi phí nhựa và điện theo bố trí bảy phần.](site/assets/studio/cost.webp)

Các ảnh này dùng tệp đã mở lại. Để xem thêm số đo khớp trong **Preset**, hãy phân tích trực tiếp từ bản xem trước còn dữ liệu khớp.

</details>

## Cập nhật

Nếu đang dùng v0.6 hoặc v0.7.0, hãy [tải tệp mới](https://github.com/devbaoo/invora-print-studio/releases/latest) vào thư mục riêng và giữ bản cũ đến khi kiểm tra xong. Từ v0.7.1, mở **Cài đặt → Kiểm tra cập nhật**. Invora kiểm tra kích thước và SHA-256 của tệp tải về. Lưu công việc trước khi chọn **Khởi động lại để cập nhật**.

## Dành cho người phát triển

Bản tải về là ứng dụng **Tauri 2 + React + Three.js**. **`invora-studio.exe` là chương trình Rust riêng** trong kho mã, có CLI và giao diện egui cũ. Các lệnh CLI bên dưới không áp dụng cho `invora-print-studio.exe`.

### Biên dịch trên Windows

Cài Rust stable, Visual Studio Build Tools với C++ và Windows SDK. Để biên dịch ứng dụng Tauri và chạy kiểm thử giao diện, dùng thêm WebView2 và Node.js 24 với npm. Chạy PowerShell tại thư mục gốc của kho mã:

```powershell
# CLI: target\release\invora-studio.exe
cargo build --release --locked --bin invora-studio

# Ứng dụng: src-tauri\target\release\invora-print-studio.exe
npm --prefix ui ci
npm --prefix ui run build
cargo build --release --locked --manifest-path src-tauri/Cargo.toml
```

### CLI

Thay `model.3mf` bằng tệp của bạn và chọn tên đầu ra mới. `analyze` báo kích thước, thể tích, số phần, số tam giác và độ kín của lưới. Dùng `preset` hoặc `--cli` để phân tích chi tiết và tạo preset từ 3MF.

```powershell
$cli = '.\target\release\invora-studio.exe'
& $cli analyze model.3mf --json
& $cli preset model.3mf --material ender-pla --lh 0.12 --out process.json --json
& $cli --validate process.json --json
& $cli split model.3mf --mode z --z 60 --joint keyed --out parts.3mf
& $cli cost model.3mf --material pla-plus --batch 2 --tariff tier3 --vat 8 --json
& $cli --help
```

| Tác vụ | Tùy chọn và giới hạn |
| --- | --- |
| Preset | 13 loại nhựa, 8 nhóm hình học. `--lh`: `auto`, `0.08`, `0.12`, `0.16`, `0.20`, `0.24`, `0.28` mm. Có thể đặt `--archetype`, `--orientation`, `--support`, `--interface`, `--interface-slot` và `--light-colors`. |
| Lưu hoặc cài | `--name` đặt tên, `--export-next` lưu cạnh 3MF, `--out` chỉ định tệp. `--install` cài Process, `--install-filament` cài preset nhựa. `--overwrite` cho phép ghi đè preset. |
| Tách | `split` cắt phẳng trên 3MF/STL/OBJ. `--mode auto` có thể giữ nguyên phần không tách được. `--z` tính từ đáy mẫu, theo mm. `--joint`: `keyed`, `tapered`, `dovetail`. Dùng `--clearance`, `--arrange-plate` hoặc `--keep-assembled`. Để vẽ nhiều đường trên bề mặt, dùng ứng dụng Tauri. |
| Chi phí | `--price-per-kg` (VND/kg), `--watts` (mặc định 150 W), `--tariff` (`tier1` đến `tier5`, mặc định `tier3`, hoặc `commercial`), `--rate` (giá riêng, VND/kWh), `--vat` (mặc định 8%). |

Với 3MF, `cost` ưu tiên kết quả từ OrcaSlicer, Bambu Studio hoặc PrusaSlicer nếu chạy được, sau đó dùng dữ liệu cắt lớp trong tệp, cuối cùng mới ước tính. Với STL/OBJ, CLI chỉ ước tính từ lưới. Chỉ định trình cắt lớp qua `--slicer` hoặc `INVORA_SLICER`, SolidCraft qua `INVORA_SOLIDCRAFT`. Bảng giá và hệ số hiệu chỉnh nằm trong `%APPDATA%\Invora\` (`prices.json`, `calibration.json`).

### Kiểm thử

```powershell
cargo test --release --locked
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --manifest-path src-tauri/Cargo.toml --lib
node --test ui/tests/*.test.ts
```

[Quy tắc preset](docs/PRESET_RULES.md) · [Cắt và ghép](docs/SPLITTING.md) · [SolidCraft](docs/SOLIDCRAFT.md) · [Chi phí](docs/SLICER_COST.md) · [Giấy phép MIT](LICENSE) © 2026 devbaoo
