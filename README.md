# NBAwidget

Tỉ số NBA trực tiếp trên taskbar Windows 10/11.

## Dùng thử

Tải `NbaWidget-win-x64` từ lần chạy mới nhất trong tab **Actions**, giải nén rồi chạy `NbaWidget.exe` (không cần cài gì thêm).
File chưa ký số nên SmartScreen có thể cảnh báo.

- Taskbar hiện trận của đội bạn theo dõi; hôm đó đội không đá thì hiện trận đang diễn ra. Lăn chuột trên widget để chọn trận khác.
- Bấm trái (widget hoặc icon khay): mở bảng, chia ba nhóm Đang diễn ra, Sắp diễn ra, Kết thúc. Bấm một trận để xem Tóm tắt, Thống kê hai đội, Box score, Diễn biến; nút "Theo dõi" giữ trận đó trên taskbar.
- Mọi giờ và ngày đều theo múi giờ của máy.
- Tab Xếp hạng: hai miền, chia nhóm playoffs, play-in và ngoài playoffs.
- Bàn phím: ← → đổi ngày hoặc miền, Ctrl+Tab đổi trang, Tab và ↑ ↓ di chuyển, Enter hoặc Space chọn, P theo dõi trận, Esc đóng.
- Bấm phải: menu ẩn/hiện, làm mới, cài đặt, thoát.
- Cài đặt: đội theo dõi (có ngôi sao), vị trí trái/phải trên taskbar, chạy cùng Windows. Lưu tại `%AppData%\NbaWidget\settings.json`.
- Mất kết nối: chữ trên taskbar mờ đi, bảng báo dữ liệu có thể đã cũ và giờ cập nhật cuối.

Logo đội được tải từ ESPN một lần rồi lưu ở `%LocalAppData%\NbaWidget\logos`.

## Phát triển

Viết bằng Rust, gọi thẳng Win32: không runtime, không thư viện giao diện. File `.exe` chỉ dùng DLL có sẵn của Windows.

```bash
cargo test --lib                                        # chạy ở đâu cũng được
cargo build --release --target x86_64-pc-windows-gnu    # build được cả trên Windows lẫn Linux (cần mingw-w64)
```

- `src/*.rs`: đọc API, nhịp cập nhật, chọn trận hiển thị, cài đặt. Không phụ thuộc Windows nên test được.
- `src/win/`: cửa sổ trên taskbar, bảng (trận đấu, xếp hạng, cài đặt), icon khay, mạng (WinHTTP), vẽ (GDI+).
- `tests/smoke.ps1`, `tests/memory.ps1`: bấm thử app thật và đo RAM, chạy trên GitHub Actions. Build lỗi nếu vượt 10 MB.

Dữ liệu lấy từ API không chính thức của ESPN, có thể thay đổi bất cứ lúc nào.

## Giới hạn hiện tại

Chỉ hiện trên taskbar ngang của màn hình chính. Widget tự tìm chỗ trống giữa các nút trên taskbar và thu gọn khi chật: bỏ logo, rồi bỏ trạng thái. Chỉ khi taskbar đầy hẳn nó mới che nút.

Font chữ: [Inter](https://github.com/rsms/inter), rút gọn và nhúng sẵn trong app, theo giấy phép SIL OFL (`fonts/OFL.txt`).
