Trình duyệt SKANPro cho Windows 11, bản 0.4.6.

## Cài đặt

Đã có SKANPro 0.4.0 đến 0.4.5: bấm nút **Cập nhật** trên thanh trên cùng, không cần tải gì.

Máy chưa có SKANPro:

1. Tải [SKANPro-Setup.exe](SKANPro-Setup.exe), nằm cùng thư mục với ghi chú này.
2. Mở tệp. Windows có thể hiện "Windows đã bảo vệ máy tính của bạn" vì tệp chưa có chữ ký của nhà phát hành: bấm **Thông tin thêm**, rồi **Vẫn chạy**.
3. Chọn ổ đĩa (hoặc bấm **Đổi** để chọn thư mục khác), rồi bấm **Cài đặt**.

## Có gì mới so với 0.4.5

- **Tab ẩn đang tốn CPU được cho ngủ sau 5 giây.** Khi chuyển sang tab khác, tab nào ở nền vẫn chạy nặng (từ 2% một nhân CPU trở lên) sẽ được tạm dừng sau 5 giây: trang giữ nguyên mọi thứ, chỉ không chạy nữa nên không tốn CPU. Trước đây phải chờ 5 phút. Đo trên máy thử với 9 tab ẩn, trong đó 3 tab chạy nặng: CPU dùng trong mỗi 10 giây giảm từ khoảng 8 giây xuống còn 0,1 giây.
- **Quay lại tab không phải tải lại.** Rê chuột lên ô tab ở dock, hoặc nhấn Ctrl để chuyển tab, là tab được đánh thức ngay, trước cả lúc bấm. Đo trên máy thử: quay lại mất 30 đến 60 ms (phần nghìn giây), trang ở đúng chỗ cũ, không tải lại.
- **Tab đang làm việc cho bạn thì không bị cho ngủ:** đang phát tiếng hoặc đang ở trình phát video nhỏ (hay vừa như vậy trong 5 phút qua), trang chat đang giữ kết nối, trang được phép gửi thông báo, trang đang gửi tệp lên, trang có tiêu đề đổi khi đang ẩn (đồng hồ đếm giờ, số tin chưa đọc).
- Tab yên lặng (gần như không tốn CPU) vẫn thức như trước: cho chúng ngủ không bớt được RAM thật, mà còn có thể làm hỏng việc trang đang làm. Tab ẩn quá 30 phút vẫn ngủ hẳn như trước. Tắt "Cho thẻ nền ngủ" (Cài đặt, Hiệu năng) thì không tab nào bị cho ngủ.
