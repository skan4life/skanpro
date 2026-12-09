Trình duyệt SKANPro cho Windows 11, bản 0.4.5.

## Cài đặt

Đã có SKANPro 0.4.0 đến 0.4.4: bấm nút **Cập nhật** trên thanh trên cùng, không cần tải gì.

Máy chưa có SKANPro:

1. Tải [SKANPro-Setup.exe](SKANPro-Setup.exe), nằm cùng thư mục với ghi chú này.
2. Mở tệp. Windows có thể hiện "Windows đã bảo vệ máy tính của bạn" vì tệp chưa có chữ ký của nhà phát hành: bấm **Thông tin thêm**, rồi **Vẫn chạy**.
3. Chọn ổ đĩa (hoặc bấm **Đổi** để chọn thư mục khác), rồi bấm **Cài đặt**.

## Có gì mới so với 0.4.4

- **Video YouTube do card đồ họa giải.** Trên máy có card đồ họa không giải được AV1 (ví dụ GTX 16, RTX 20, Intel UHD 630), YouTube trong SKANPro gửi video bằng VP9 hoặc H.264, loại mà card đồ họa giải được, thay vì AV1 mà CPU phải tự giải. Cùng độ nét, CPU nhẹ hơn, máy mát hơn. Máy có card giải được AV1 thì vẫn dùng AV1. Các trang khác không đổi gì. Muốn xem: bấm chuột phải vào video YouTube, chọn mục cuối cùng (Stats for nerds); dòng Codecs ghi vp09 hoặc avc1 là card đồ họa đang giải.
- **Chuyển động theo đúng nhịp màn hình.** Thanh trên, dock và các bảng bắt đầu mỗi khung hình ngay sau lúc màn hình làm tươi, nên không còn khung hình bị hiện lặp giữa lúc chuyển động. Đo trên máy thử khi rê chuột dọc dock: 0 khung lặp trong 710 khung, cách cũ 11 khung lặp trong 699 khung. Màn hình 144 Hz, 240 Hz hay cao hơn (đến 500 Hz) được dùng hết nhịp; trước đây tối đa 165 Hz.
- Đứng yên thì SKANPro vẫn không thức dậy lần nào, như trước.
