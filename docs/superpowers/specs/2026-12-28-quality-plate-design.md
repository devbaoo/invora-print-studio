# Xếp bàn ưu tiên chất lượng và cài preset sau khi tách khớp

**Phương án A đã chọn · Thiết kế đề xuất để duyệt · Nền: Invora Print Studio v0.8.2**

## Người dùng nhận được gì?

Sau khi tách khớp, người dùng xem tư thế in thực tế của từng phần, xuất 3MF đã xếp và có thể cài preset cho đúng bàn in mà không rời màn hình Cắt khớp. Dùng máy SPARKX i7 (260 × 260 × 255 mm), đầu phun và vật liệu đang chọn. Không cần cài preset để xuất.

```text
[ Ghép lại ] [ Tách rời ] [ Bàn in ]
Bàn 1 / 2    ‹  ›          4 mảnh
Chất lượng cao             [ Tối ưu lại ]
PLA · 0,4 mm · thông số đề xuất của bàn này
[ Xem và chỉnh preset ]
[ Cài preset ]             [ Xuất 2 tệp 3MF ]
```

Số bàn và thông số trên chỉ minh họa. Giữ lối quay lại sửa đường cắt, xem cặp khớp, phân tích và mở SolidCraft. Có tiếng Việt và Anh.

## Các phương án

- **A — Ưu tiên chất lượng (đã chọn):** chọn tư thế từng mảnh theo khả năng in trước, rồi xếp lên một hoặc nhiều bàn. Có thể tốn thêm lượt in.
- **B — Ưu tiên một bàn:** đổi tư thế để nhét vừa; có thể tăng dấu support ở mặt đẹp hoặc làm yếu vùng khớp. Không chọn.
- Hiện tại chế độ tách bề mặt giữ thân đứng, xoay chốt lên rồi xếp hàng; nếu thiếu chỗ có thể báo lỗi toàn bộ. Giữ lựa chọn tắt xếp bàn để xuất dạng lắp ráp, không coi đó là tư thế đã tối ưu.

## Quy tắc chọn tư thế

- Áp dụng khi bật xếp bàn cho kết quả tách khớp tự động và vẽ tay theo bề mặt. Với cắt mặt phẳng/mảng, chỉ dùng bộ xếp mới khi xác định được mảnh chứa từng chốt và lỗ. Bản v0.8.2 chưa cung cấp thông tin này cho các kiểu cắt đó: giữ cách xếp và xuất hiện có, ghi rõ chưa tối ưu theo khớp, không suy đoán vị trí tiếp xúc. Không thay đổi luồng tách theo màu, tệp gốc, lưới cắt, thứ tự lắp, kích thước và dung sai. Chỉ xoay và tịnh tiến các mảnh in. Không tự cắt thêm, thu nhỏ, làm phẳng hoặc gộp mảnh.
- Thử hướng gốc, hướng chốt, các mặt phẳng đỡ lớn, mặt cắt phù hợp và một số góc nghiêng. Không mặc định mọi mặt cắt đều phẳng. Loại tư thế ngoài khổ, không tiếp xúc bàn, chỉ tì trên chốt hoặc không ổn định. Nếu không tìm được tư thế an toàn cho một mảnh trên bàn trống, nêu tên mảnh và gợi ý tách nhỏ hoặc chỉnh hướng; không xuất âm thầm thiếu mảnh.
- So sánh các tư thế hợp lệ theo thang chuẩn hóa: 35% chất lượng mặt ngoài (tránh mặt chi tiết úp xuống, hạn chế hiệu ứng bậc thang); 25% khớp (hướng lớp ở chân chốt, nguy cơ võng lỗ và kẹt support); 20% vùng nhô và nguy cơ sẹo support; 15% bám bàn và ổn định (diện tích lớp đầu, độ cao, vị trí trọng tâm tương đối); 5% thời gian/vật liệu ước tính. Ưu tiên mặt khuất hoặc mặt ghép khi an toàn. Dùng đặc trưng hình học để ước lượng vùng nhiều chi tiết, không tuyên bố tự nhận diện chính xác khuôn mặt. Chọn kết quả lặp lại được, giới hạn thời gian tính bằng sàng lọc thô và xác minh trên lưới đầy đủ. Đây là ước tính FDM, không phải bảo đảm bản in đẹp nhất.

## Xếp bàn, xem trước và xuất

1. Hạ đáy mỗi mảnh xuống Z = 0. Có thể xoay quanh trục Z để tận dụng chỗ trống nhưng không đổi hướng lớp để ép vừa. Xếp theo hình chiếu, kiểm tra giới hạn XYZ, lề bàn, khe hở, dự phòng cho brim và support. Dùng khe 8 mm hiện tại làm mức tối thiểu giữa các mảnh, tăng theo nhu cầu. Không thể biết chính xác đường chạy support trước khi slice; nhắc kiểm tra trong slicer nếu cần.
2. Không vừa thì thêm bàn. Mỗi mảnh xuất hiện đúng một lần trên toàn bộ các bàn. Nếu preset tự động cần lề rộng hơn dự tính, xếp lại có giới hạn và kiểm tra lại; nếu người dùng đổi thông số làm mất khoảng hở, báo cần tối ưu lại trước khi dùng bố trí đó. Tránh vòng lặp tính lại vô hạn.
3. Lưu bố trí đã kiểm tra với mã kết quả, danh sách mảnh và phép biến đổi theo bàn. Chế độ Bàn in hiển thị tọa độ xuất thực tế, không kéo giãn, không áp độ tách rời hay vẽ ký hiệu khớp sai vị trí. Ghép lại và Tách rời giữ tọa độ gốc. Cho chuyển bàn, xem lý do chọn hướng và cảnh báo bất ổn. Thao tác chỉ ẩn mảnh trên màn hình không được làm mất mảnh khi xuất. Tối ưu lại không sửa đường cắt.
4. Một bàn: giữ tên 3MF người dùng chọn. Nhiều bàn: cho xem danh sách trước khi lưu; một lần xuất tạo `ten_ban-01.3mf`, `ten_ban-02.3mf`, … trong thư mục đã chọn. Mỗi tệp chứa các đối tượng riêng biệt của đúng bàn đó, mở độc lập. Kiểm tra mọi đường dẫn, không ghi đè tệp nguồn, hỏi trước khi thay thế, báo rõ tệp đã lưu hoặc lỗi từng tệp; không báo thành công nếu lưu thiếu. STL và SolidCraft vẫn có thể dùng với bàn đang chọn khi có nhiều bàn, ghi rõ phạm vi thao tác.

## Preset theo bàn

- Nút **Cài preset** nằm ngay cạnh **Xuất 3MF**. Nếu có nhiều bàn, cài cho bàn đang xem, hiển thị rõ số bàn và tên riêng để tránh trùng. Xuất 3MF lưu tất cả các bàn, không tự cài. Không cần nhúng cấu hình riêng của slicer vào 3MF tiêu chuẩn.
- Phân tích lưới đúng tư thế sẽ xuất trên từng bàn, dùng lại bộ tạo và kiểm tra preset Creality Print 7.3. Gợi ý chiều cao lớp, vách quanh khớp, tốc độ thành ngoài, infill, support, brim dựa vào hình học, đầu phun và vật liệu; không ép cứng thông số minh họa. Giữ lựa chọn tùy chỉnh hợp lệ. Thời gian, nhựa và chi phí là ước tính theo bàn, cộng từng bàn khi hiển thị tổng; không lấy số liệu của mô hình nguyên khối hoặc đếm một khớp hai lần ở tổng lắp ráp.
- Khi người dùng sửa riêng preset một bàn, giữ các tùy chỉnh theo nhóm mảnh trên bàn đó. Nếu tối ưu lại buộc chia nhóm thành hai bàn, cả hai kế thừa tùy chỉnh và được tính lại phần tự động. Không trộn các nhóm có tùy chỉnh khác nhau để tiết kiệm bàn. Đổi đường cắt làm thay đổi tập mảnh thì bỏ liên kết cũ, tính lại theo cài đặt chung và nhắc người dùng kiểm tra; không tự ghi lại preset đã cài.
- Cài preset quy trình khi người dùng bấm, không tự thay preset vật liệu hoặc ghi đè không hỏi. Không có Creality Print thì cho lưu preset JSON riêng. Không cài khi chưa phân tích, preset không hợp lệ hoặc kết quả đã cũ. Đổi bàn, đổi thiết lập, tải mẫu, sửa đường hoặc tối ưu lại phải vô hiệu kết quả cũ liên quan, kể cả yêu cầu còn đang chạy. Nếu chỉ cài preset thất bại, vẫn cho xuất các 3MF hợp lệ.

## Nghiệm thu

- So sánh hướng cũ/mới trên Vegeta (5 khớp tự động + eo, 7 mảnh/6 khớp) và Star Trophy v4/v5 (2 mảnh/1 khớp). Ghi nhận diện tích bám bàn, ước tính vùng cần support, độ ổn định và nguy cơ ở khớp; không khẳng định chất lượng vật lý khi chưa in thử.
- Mẫu buộc dùng từ hai bàn, một mảnh quá khổ, chi tiết tròn khó bám, nhiều chốt trên cùng mảnh và brim rộng. Không đổi tỷ lệ, không trùng/thiếu mảnh, không vượt mép; mở lại từng 3MF so với xem trước, kiểm tra đáy, vị trí, độ kín và hình học khớp.
- Thử chuyển bàn nhanh, thay đầu phun/vật liệu, sửa đường cắt, hủy lưu, trùng tên, lỗi ghi, máy không có Creality Print và cài preset vào thư mục thử. Xác nhận không cài nhầm preset của mẫu gốc. Chạy kiểm thử Rust, Tauri, UI và build Windows trên nền v0.8.2. Không cài vào cấu hình thật hay phát hành công khai trong lúc thử.

Chi tiết thuật toán tìm hướng, cấu trúc dữ liệu, giới hạn hiệu năng và cách bố trí nút trên màn hình hẹp do người triển khai quyết định theo các ràng buộc trên.
