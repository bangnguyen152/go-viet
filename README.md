# Gõ Việt

Bộ gõ tiếng Việt cho Windows 11, chạy ở khay hệ thống.

![Bảng cài đặt của Gõ Việt: phím dấu, ô gõ thử, kiểu gõ, đặt dấu, mở cùng Windows, gõ tắt và nút kiểm tra bản mới](docs/cai-dat.png)

## Tải về

Tải `GoViet-…-portable.zip` ở [bản mới nhất](https://github.com/bangnguyen152/go-viet/releases/latest), giải nén ra chỗ cố định rồi mở `go-viet.exe`. Không cần cài đặt. App chưa ký số nên Windows có thể cảnh báo khi mở lần đầu.

## Chạy từ mã nguồn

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

Mục "Khởi động cùng Windows, quyền Administrator" hỏi UAC một lần, chép chương trình vào `C:\Program Files\Go Viet`, rồi tạo tác vụ `GoViet` trong Task Scheduler. Phải chép vì file nằm ở thư mục thường có thể bị chương trình khác thay để chiếm quyền admin. Khi cập nhật, Windows hỏi UAC thêm một lần.

## Cấu trúc

- `crates/engine`: bộ xử lý chữ, không phụ thuộc Windows hay thư viện ngoài. Nhận từng phím, trả về số ký tự cần xoá và chữ cần chèn.
- `crates/app`: bắt phím, chèn chữ, icon ở khay và bảng cài đặt (chạy ở tiến trình riêng). Giao diện vẽ trên control gốc của Windows; không dùng WebView2 vì nó tự gửi dữ liệu chẩn đoán cho Microsoft. Thư viện ngoài: `windows-sys`, `serde`, `serde_json`, `minisign-verify`.

## Đóng gói bản portable

```powershell
powershell -ExecutionPolicy Bypass -File scripts\package.ps1
```

Tạo `dist\GoViet-<phiên bản>-portable.zip` gồm chương trình và hướng dẫn cho người dùng, kèm mã SHA-256. Script dừng nếu file còn chứa tên tài khoản của máy build hoặc cần Visual C++ Redistributable.

Bản này chưa ký số, nên SmartScreen có thể cảnh báo trên máy khác. "Portable" nghĩa là không cần cài; cài đặt vẫn lưu ở `%APPDATA%`, không đi theo thư mục.

## Cập nhật và phát hành

App tải `update.json` và chữ ký của nó từ bản mới nhất trên GitHub Releases. Chỉ khi chữ ký khớp với khoá công khai có sẵn trong app, phiên bản mới hơn và SHA-256 của `go-viet.exe` đúng thì mới ghi file. Bản mới phải chạy thử được trước khi thay bản cũ; nếu khay không lên trong 15 giây thì bản cũ được đưa lại.

Phát hành bản mới:

1. Tăng `version` trong `crates/app/Cargo.toml`, chạy `cargo check` để cập nhật `Cargo.lock`.
2. Thêm mục `## vX.Y.Z` vào `CHANGELOG.md`. Dòng đầu hiện trong app.
3. Commit, rồi đẩy tag `vX.Y.Z`. GitHub Actions chạy test, build, ký và đăng.

Khoá bí mật nằm trong secret `GO_VIET_SIGNING_KEY` của repo, khoá công khai là `packaging/update.pub`. Chưa có `update.pub` thì nút cập nhật báo không có chức năng này. Mất khoá thì các bản đã cài không cập nhật được nữa; lộ khoá thì người khác phát hành được bản giả, vì vậy tài khoản GitHub cần bật xác thực hai bước.

Thử toàn bộ luồng với máy chủ và khoá giả trên máy này, gồm cả bản giả mạo và bản hỏng (thoát bộ gõ trước):

```powershell
powershell -ExecutionPolicy Bypass -File scripts\check-update.ps1
```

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

Chỉ kết nối mạng khi bấm "Kiểm tra bản mới", từ tiến trình của bảng cài đặt, tới GitHub Releases. GitHub thấy địa chỉ IP như khi mở một trang web; không có dữ liệu nào khác được gửi. Chỉ giữ từ đang gõ trong bộ nhớ và xoá khi hết từ; không ghi phím ra file hay log. Chỉ cài đặt và danh sách gõ tắt được lưu.

## Lộ trình

1. Bộ xử lý Telex kèm test (xong)
2. Bắt phím và icon ở khay hệ thống (xong)
3. Bảng cài đặt và gõ tắt (xong)
4. Bản portable (xong)
5. Nút cập nhật (xong)

## Giấy phép

[MIT](LICENSE)
