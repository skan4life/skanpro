Trình duyệt SKANPro cho Windows 11, bản 0.4.8.

## Cài đặt

Đã có SKANPro 0.4.0 đến 0.4.7: bấm nút **Cập nhật** trên thanh trên cùng, không cần tải gì.

Máy chưa có SKANPro:

1. Tải [SKANPro-Setup.exe](SKANPro-Setup.exe), nằm cùng thư mục với ghi chú này.
2. Mở tệp. Windows có thể hiện "Windows đã bảo vệ máy tính của bạn" vì tệp chưa có chữ ký của nhà phát hành: bấm **Thông tin thêm**, rồi **Vẫn chạy**.
3. Chọn ổ đĩa (hoặc bấm **Đổi** để chọn thư mục khác), rồi bấm **Cài đặt**.

## Có gì mới so với 0.4.7

### Lối tắt ghim và dock

- **Nút ghim giờ là ngôi sao**, luôn nằm ở cuối thanh địa chỉ.
- **Lối tắt đã ghim luôn hiện**, ngay cạnh thanh địa chỉ, cái mới nhất ở gần nhất; không cần đưa chuột lên nữa. Bấm vào thanh địa chỉ thì nó phồng ra và đẩy các lối tắt sang bên, những cái cũ nhất gấp vào sau nút ». Bấm một lối tắt trong lúc đang gõ thì thanh địa chỉ thu lại ngay. Muốn chúng nằm ẩn như trước: tắt "Luôn hiện lối tắt đã ghim" (Ctrl+Shift+B, menu ⋯, hoặc Cài đặt, Duyệt web).
- **Kéo thẻ trong dock không còn dính vào chuột**: buông ở đâu thẻ nằm ở đó, kéo được tới tận chỗ cuối, thẻ nhấc lên khi cầm và nảy nhẹ khi đặt xuống. Đang giữ thẻ thì dock không tự ẩn.

### Mở nhanh hơn

- **Lối tắt ghim của trang web đang xem mở gần như ngay**: đang ở YouTube mà bấm lối tắt YouTube, SKANPro bấm vào chính đường dẫn trên trang thay vì tải lại cả trang, nên trang hiện sau khoảng 0,2 giây thay vì hơn 1 giây (đo trên máy thử). Trang nào không có đường dẫn đó, hoặc tự lấy cả trang mới từ máy chủ (như GitHub), thì vẫn tải như trước.

### Lịch sử và tải xuống mở ngay bên cạnh

- **Ctrl+H và Ctrl+J mở một bảng nhỏ ngay dưới nút menu**, như Edge, không mở thẻ mới. "Lịch sử" và "Tải xuống" trong menu ⋯ cũng vậy. Bảng lịch sử có ô tìm sẵn: gõ là tìm, Enter mở trang đầu tiên tìm được. Bấm ra chỗ khác hoặc nhấn Esc là bảng tự đóng, không cần nút X. Trang đầy đủ vẫn còn: "Mở trang Lịch sử", "Tất cả tải xuống" ở cuối bảng.

### Video thu nhỏ

- **Công tắc "Tự thu nhỏ khi chuyển thẻ" nằm ngay trên video**: trên YouTube nó ở cạnh nút bánh răng của trình phát, ở trang khác là nút nhỏ phía trên nút thu nhỏ. Bật thì video đang phát tự thu nhỏ khi bạn sang thẻ khác, quay lại thẻ thì video về chỗ cũ. SKANPro nhớ lựa chọn cuối cùng của bạn (cũng có trong Cài đặt, Video).

### Đôi mắt SKANPro

- **Mắt biểu cảm theo chữ bạn gõ** vào ô tìm của trang Thẻ mới: vui, buồn, giận, khóc, ngạc nhiên, cả thảy 20 kiểu. SKANPro đoán bằng một bảng từ nhỏ viết bằng Rust, mất vài phần triệu giây, không dùng AI, chữ không đi đâu cả. Tắt "Mắt biểu cảm theo chữ bạn gõ" (Cài đặt, Giao diện) nếu chỉ muốn mắt cử động.
- **Để yên 3 phút là buồn ngủ, 5 phút là ngủ hẳn**, chỉ bấm vào mới thức. Bấm nhiều quá thì đeo bịt mắt cướp biển. Thêm vài trò đùa và mũ theo dịp, Tết tính theo lịch Việt Nam.
- **Chỗ nào có logo thì mắt cũng sống**: góc trang Cài đặt, mục Giới thiệu, hình xem trước trong Cài đặt, trình cài đặt, góc góp ý.
- **Mục Giới thiệu viết lại**: "Tối ưu đến tận cùng, chất lượng ở mức cao nhất."

### Góc góp ý

- **Menu ⋯, "Gửi góp ý"** (hoặc Alt+Shift+I): viết vài dòng, thêm tới 4 ảnh (dán, kéo thả, hoặc ảnh trang bạn vừa xem), rồi bấm **Gửi**. Mỗi góp ý thành một mục trong kho riêng skanpro-feedback trên GitHub của anh, qua một trạm nhỏ trên Cloudflare của anh giữ khoá; trong SKANPro không có khoá nào. Ảnh được làm lại trước khi gửi, nên thông tin ẩn trong ảnh chụp (chụp ở đâu, bằng máy gì) không đi theo. "Kèm phiên bản SKANPro và hệ thống" và cách liên lạc đều tuỳ người gửi.

### Tiện ích tự làm

- **Thêm được tiện ích tự làm, như Chrome và Edge**: bật "Chế độ nhà phát triển cho tiện ích" (trang Tiện ích, hoặc Cài đặt, Duyệt web), rồi bấm "Nạp thư mục tiện ích" (thư mục có tệp manifest.json) hoặc "Thêm từ tệp .crx/.zip". SKANPro chép tiện ích vào hồ sơ của bạn; sửa tệp xong thì bấm "Tải lại" trên thẻ của nó. Tiện ích viết theo Manifest V2 thì lõi trình duyệt không còn chạy.

### Nhập dữ liệu từ trình duyệt khác

- **Cài đặt có mục mới "Nhập dữ liệu"**, giống trang nhập của Edge: chọn mật khẩu, thanh dấu trang (thành lối tắt ghim) và lịch sử từ Edge, Chrome và các trình duyệt khác trên máy.
- **"Nhập dữ liệu mỗi lần khởi động"** (tắt sẵn): bật lên thì mỗi lần SKANPro mở, cái mới trong trình duyệt bạn chọn tự sang. Đọc thẳng trên máy, không gửi đi đâu, không cần đăng nhập. Những gì bạn đã lưu, sửa hay xoá trong SKANPro không bị đụng tới. SKANPro không bao giờ tự hỏi chuyện này.
- Không có đồng bộ giữa các máy (anh nói chưa cần), cũng không có đăng nhập Google để lấy mật khẩu.

### Dùng lâu vẫn mượt

- **SKANFkinAD trên YouTube nhẹ hơn**: phần canh quảng cáo trên trình phát giờ tốn khoảng 8 mili giây mỗi 30 giây, trước là 71.
- Sửa: mở lại đúng trang đang xem (ví dụ nhấn Enter trên thanh địa chỉ) không còn làm thẻ mất tên trang.
