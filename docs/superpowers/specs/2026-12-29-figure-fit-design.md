# Chất lượng figure và khớp vuông — Invora Print Studio

Mục tiêu: giảm bậc thang và lỗ rỗ ở đỉnh, giảm sẹo khi bóc support, giảm độ rơ và viền nối trên figure lắp ghép như Vegeta. Đây là thông số thử nghiệm, không phải kết quả in đã đo. Ưu tiên chất lượng hơn tốc độ. Giữ Smart Print Layout và các sửa lỗi cài preset Creality trên nhánh `feature/quality-plate` (963c733); không ghi đè preset, website hoặc ứng dụng đang chạy.

## Approaches

- A: độ hở cố định 0,12–0,15 mm mỗi bên, dễ chỉnh nhưng không theo kích thước.
- B: ép 0,08–0,10 mm, tăng nguy cơ kẹt hoặc nứt ở chi tiết nhỏ.
- C (đã chọn): chốt vuông có vát dẫn, tự tính theo kích thước trong khoảng A, vẫn chỉnh tay được. In mẫu chọn mức phù hợp máy và cuộn nhựa trước khi in tượng.

## Bề mặt và support

Trên SPARKX i7 đầu 0,4 mm, figure PLA ở Auto ưu tiên lớp 0,08 mm, mặt trên 12 lớp tối thiểu 0,96 mm, 28 mm/s, flow 1,00, Gyroid 15%. Dùng preset cha Standard đúng chiều cao đã cài. Các vòng ở mặt cong có thể do bậc lớp; không thay đường thẳng monotonic bằng đồng tâm. Chỉ là mặt trên phẳng phù hợp, không là toàn tượng. Với support PLA cùng vật liệu, 4 lớp tiếp xúc trên, khoảng đường 0,20 mm và tốc độ 25 mm/s; kiểm soát khe Z theo vật liệu, không tự ý áp dụng khe 0 cho cùng vật liệu. Ưu tiên tư thế tránh để vùng nhiều chi tiết và vành ghép nằm trên support khi có tư thế ổn định hơn. Giữ lựa chọn thủ công, chế độ tắt support, đầu phun khác, vật liệu khác và preset kỹ thuật.

## Khớp và đường ghép

Mặc định mới cho cắt figure: chốt vuông vát góc nhẹ, đầu dẫn hướng, ổ cái bù theo pháp tuyến mỗi cạnh. Đề xuất kỹ thuật: rộng đến 6 mm dùng 0,12 mm mỗi bên, từ 12 mm dùng 0,15 mm, nội suy giữa hai mốc; chỉnh tay dùng đúng trị số. Đáy lỗ dư 0,25 mm mặc định, không dùng dư đáy để tách hai mặt. Ưu tiên chốt lớn vừa vùng cắt mà vẫn giữ thành tối thiểu 1,60 mm; tính cả góc và miệng lỗ. Giữ lựa chọn các loại chốt cũ. Vành ngoài hai nửa trùng nhau, chỉ chừa thoát nhựa nhỏ bên trong, không làm thay đổi hình dáng ngoài. Ưu tiên đường lõm tự nhiên khi gợi ý hoặc căn nét cắt, không di chuyển đường đã xác nhận. Không xuất khớp xuyên vỏ hoặc không lắp được.

## Nghiệm thu

Đối chiếu preset tạo trực tiếp và theo bàn, đo kích thước trên mesh xuất 3MF và kiểm tra kín lưới. Cung cấp mẫu 3MF thử ba độ hở 0,12 / 0,15 / 0,20 mm mỗi bên, có chỉ dẫn nhận biết. Kiểm tra tự động không thay cho in thật: dùng cùng máy, nhựa và tỉ lệ 100%; chọn mức nhỏ nhất có thể ấn bằng tay sát mặt mà không phải ép mạnh. Không tự phát hành hoặc thay thế bản đang mở.
