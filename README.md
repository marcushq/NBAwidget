# NBAwidget

Tỉ số NBA trực tiếp trên taskbar Windows 10/11.

## Dùng thử

Tải `NbaWidget-win-x64` từ lần chạy mới nhất trong tab **Actions**, giải nén rồi chạy `NbaWidget.exe` (không cần cài gì thêm).
File chưa ký số nên SmartScreen có thể cảnh báo.

- Bấm trái (widget hoặc icon khay): mở bảng tất cả các trận. Trận đáng chú ý nhất nằm trên cùng, cỡ lớn. Bấm vào một trận để xem điểm từng hiệp và cầu thủ dẫn đầu; bấm hình ghim (hoặc phím P) để giữ trận đó trên taskbar.
- Trong bảng: ◀ ▶ xem các ngày trước, sau (ngày theo lịch Mỹ); tab Xếp hạng xem thứ hạng hai miền. Bàn phím: ← → đổi ngày hoặc miền, Ctrl+Tab đổi trang, Tab và ↑ ↓ di chuyển, Enter chọn.
- Lăn chuột: đổi trận. Widget tự chuyển sau 8 giây, ưu tiên trận đã ghim, đội yêu thích, rồi trận đang đấu.
- Bấm phải: menu ẩn/hiện, làm mới, cài đặt, thoát.
- Cài đặt: đội yêu thích, vị trí trái/phải trên taskbar, chạy cùng Windows. Lưu tại `%AppData%\NbaWidget\settings.json`.
- Chữ mờ đi nghĩa là đang mất kết nối và tỉ số có thể đã cũ.

Logo đội được tải từ ESPN một lần rồi lưu ở `%LocalAppData%\NbaWidget\logos`.

## Phát triển

Viết bằng Rust, gọi thẳng Win32: không runtime, không thư viện giao diện. File `.exe` chỉ dùng DLL có sẵn của Windows.

```bash
cargo test --lib                                        # chạy ở đâu cũng được
cargo build --release --target x86_64-pc-windows-gnu    # build được cả trên Windows lẫn Linux (cần mingw-w64)
```

- `src/*.rs`: đọc API, nhịp cập nhật, chọn trận hiển thị, cài đặt. Không phụ thuộc Windows nên test được.
- `src/win/`: cửa sổ trên taskbar, bảng Fluent (trận đấu, xếp hạng, cài đặt), icon khay, mạng (WinHTTP), vẽ (GDI+).
- `tests/smoke.ps1`, `tests/memory.ps1`: bấm thử app thật và đo RAM, chạy trên GitHub Actions. Build lỗi nếu vượt 10 MB.

Dữ liệu lấy từ API không chính thức của ESPN, có thể thay đổi bất cứ lúc nào.

## Giới hạn hiện tại

Chỉ hiện trên taskbar ngang của màn hình chính. Widget tự tìm chỗ trống giữa các nút trên taskbar và thu gọn khi chật: bỏ tên đội, rồi bỏ trạng thái. Chỉ khi taskbar đầy hẳn nó mới che nút.

Font chữ: [Inter](https://github.com/rsms/inter), rút gọn và nhúng sẵn trong app, theo giấy phép SIL OFL (`fonts/OFL.txt`).
