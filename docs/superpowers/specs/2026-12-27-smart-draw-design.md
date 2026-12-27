# Vẽ vòng cắt theo bề mặt

Người dùng đã duyệt việc tự hoàn thiện một nét ngang ở phía trước eo thành đường khép kín. Giữ 5 khớp tự động, cho xem và chỉnh vòng mới trước khi tách. Trên mẫu Vegeta, mục tiêu là 7 mảnh kín và 6 khớp, không cắt ngang tay.

## Các hướng đã cân nhắc

- Chỉ bỏ chặn kiểu Ring: không giải quyết hai cơ chế cắt khác nhau, có nguy cơ cắt cả tay. Không dùng.
- Chỉ nhận vòng khép kín bằng tay: chính xác nhưng buộc người dùng vẽ mặt sau. Giữ làm cách đặt điểm chính xác, không bắt buộc.
- **Đã chọn: hoàn thiện nét theo lưới 3D.** Lọc điểm trùng, rung và đoạn thừa nhẹ; tìm vòng cục bộ gần nét, ưu tiên rãnh gần đó, bảo toàn độ nghiêng có chủ ý. Cho phép tự chỉnh trong phạm vi nhỏ, không đoán khi thiếu dữ liệu hoặc có nhiều vòng tương đương.

## Hành vi

Vẽ đường nhận cả kéo nét và đặt điểm; Vòng hoặc Tự động trong lúc có đường bề mặt sử dụng cùng cơ chế hoàn thiện cho nét vòng. Hiển thị vòng thực đã khép và cho sửa/hoàn tác. Nếu không khép an toàn, giữ bản nháp, tô đoạn cần sửa và hướng dẫn cụ thể bằng ngôn ngữ ứng dụng. Không hạ tiêu chuẩn kín lưới, độ dày, lắp khớp và xuất tệp. Không đổi chế độ mảng, mặt phẳng hoặc tự động cắt khi chưa xác nhận.
