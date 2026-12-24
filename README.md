# Gõ Việt

Bộ gõ tiếng Việt cho Windows 11, chạy ở khay hệ thống.

## Chạy

```powershell
cargo build --release
.\target\release\go-viet.exe
```

Thoát EVKey, UniKey hoặc OpenKey trước khi chạy. Bấm icon hoặc nhấn Ctrl + Shift để đổi tiếng Việt (V đỏ) và tiếng Anh (E xám). Chuột phải vào icon để mở menu.

Mở lại go-viet.exe khi bộ gõ đang chạy, hoặc chọn "Cài đặt và gõ tắt…" trong menu, để mở bảng cài đặt.

## Gõ tắt

Gõ `vn` rồi dấu cách, Enter, Tab hoặc dấu câu sẽ thành "Việt Nam". `VN` thành "VIỆT NAM", `Dc` thành "Được". Gõ tắt không bung khi dính liền chữ khác (`example.vn`) hoặc khi đang gõ tiếng Anh.

Phím tắt chỉ gồm chữ cái. Nội dung là một dòng, tối đa 500 ký tự: không cho xuống dòng vì ký tự này có thể tự gửi tin nhắn hoặc chạy lệnh trong terminal. Tệp nhập và xuất dùng định dạng `phím:nội dung` của UniKey.

Cài đặt lưu ở `%APPDATA%\Go Viet\settings.json`, dạng chữ thường không mã hoá, nên đừng đặt mật khẩu làm gõ tắt.

## Quyền Administrator

Chạy quyền thường thì gõ được ở hầu hết ứng dụng, trừ ứng dụng đang chạy quyền Administrator: Windows không cho bộ gõ thấy phím ở đó.

Mục "Khởi động cùng Windows, quyền Administrator" hỏi UAC một lần, chép chương trình vào `C:\Program Files\Go Viet`, rồi tạo tác vụ `GoViet` trong Task Scheduler. Phải chép vì file nằm ở thư mục thường có thể bị chương trình khác thay để chiếm quyền admin. Sau khi build bản mới, tắt rồi bật lại mục này từ bản mới để cập nhật.

## Cấu trúc

- `crates/engine`: bộ xử lý chữ, không phụ thuộc Windows hay thư viện ngoài. Nhận từng phím, trả về số ký tự cần xoá và chữ cần chèn.
- `crates/app`: bắt phím, chèn chữ, icon ở khay và bảng cài đặt (chạy ở tiến trình riêng). Giao diện vẽ trên control gốc của Windows; không dùng WebView2 vì nó tự gửi dữ liệu chẩn đoán cho Microsoft. Thư viện ngoài: `windows-sys`, `serde`, `serde_json`.

## Đóng gói bản portable

```powershell
powershell -ExecutionPolicy Bypass -File scripts\package.ps1
```

Tạo `dist\GoViet-<phiên bản>-portable.zip` gồm chương trình và hướng dẫn cho người dùng, kèm mã SHA-256. Script dừng nếu file còn chứa tên tài khoản của máy build hoặc cần Visual C++ Redistributable.

Bản này chưa ký số, nên SmartScreen có thể cảnh báo trên máy khác. "Portable" nghĩa là không cần cài; cài đặt vẫn lưu ở `%APPDATA%`, không đi theo thư mục.

## Chạy test

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
```

Thử gõ thật: chạy bộ gõ, rồi chạy hai lệnh dưới và không đụng bàn phím, chuột. Lệnh thứ hai cần Edge, Excel và Word.

```powershell
cargo build --release --examples
.\target\release\examples\type_keys.exe self
powershell -ExecutionPolicy Bypass -File scripts\check-apps.ps1
```

Cần Rust 1.85 trở lên (edition 2024) và Visual Studio Build Tools có Windows SDK.

## Quy tắc gõ

- Kiểu gõ: Telex và Telex đơn giản (`w` đứng một mình không thành `ư`).
- Dấu gõ được ở cuối từ: `diepej` và `dieepj` đều ra "diệp".
- Gõ lặp phím để huỷ dấu: `ass` ra "as", `ooo` ra "oo".
- Chỉ thêm dấu khi kết quả đúng cấu trúc âm tiết tiếng Việt: `class` giữ nguyên. Từ tiếng Anh trùng cấu trúc vẫn bị thêm dấu: `test` ra "tét", muốn giữ thì gõ `tesst`.
- Đặt dấu kiểu mới (hoà) là mặc định, có tuỳ chọn kiểu cũ (hòa).

## Riêng tư

Không kết nối mạng. Chỉ giữ từ đang gõ trong bộ nhớ và xoá khi hết từ; không ghi phím ra file hay log. Chỉ cài đặt và danh sách gõ tắt được lưu.

## Lộ trình

1. Bộ xử lý Telex kèm test (xong)
2. Bắt phím và icon ở khay hệ thống (xong)
3. Bảng cài đặt và gõ tắt (xong)
4. Bản portable (xong)
