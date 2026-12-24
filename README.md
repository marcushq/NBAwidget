# NBAwidget

Tỉ số NBA trực tiếp trên taskbar Windows 10/11 và thanh menu macOS 11 trở lên.

## Dùng thử trên Windows

Tải `BallTaskbar-windows.zip` ở mục [Releases](../../releases/latest), giải nén rồi chạy `BallTaskbar.exe` (không cần cài gì thêm). BallTaskbar là bản phát hành công khai, không có logo đội; hướng dẫn dưới đây đúng cho cả hai bản, riêng thư mục lưu có tên `BallTaskbar` thay cho `NbaWidget`.

File chưa ký số nên SmartScreen có thể cảnh báo. Trước khi giải nén, bấm phải vào file zip → Properties → đánh dấu **Unblock**; hoặc bấm More info → Run anyway.

- Taskbar hiện trận của đội bạn theo dõi; hôm đó đội không đá thì hiện trận đang diễn ra. Lăn chuột trên widget để chọn trận khác.
- Bấm trái (widget hoặc icon khay): mở bảng, chia ba nhóm Đang diễn ra, Sắp diễn ra, Kết thúc. Bấm một trận để xem Tóm tắt, Thống kê hai đội, Box score, Diễn biến; nút "Theo dõi" giữ trận đó trên taskbar.
- Mọi giờ và ngày đều theo múi giờ của máy.
- Tab Xếp hạng: hai miền, chia nhóm playoffs, play-in và ngoài playoffs.
- Bàn phím: ← → đổi ngày hoặc miền, Ctrl+Tab đổi trang, Tab và ↑ ↓ di chuyển, Enter hoặc Space chọn, P theo dõi trận, Esc đóng.
- Bấm phải: menu ẩn/hiện, làm mới, cài đặt, thoát.
- Cài đặt: đội theo dõi (có ngôi sao), vị trí trái/phải trên taskbar, chạy cùng Windows. Lưu tại `%AppData%\NbaWidget\settings.json`.
- Mất kết nối: chữ trên taskbar mờ đi, bảng báo dữ liệu có thể đã cũ và giờ cập nhật cuối.

Bản có logo: logo đội được tải từ ESPN một lần rồi lưu ở `%LocalAppData%\NbaWidget\logos`.

## Dùng thử trên macOS

Tải `BallTaskbar-mac.zip` ở mục [Releases](../../releases/latest), giải nén, kéo **BallTaskbar** vào thư mục Ứng dụng (Applications) rồi mở. App chưa được Apple xác nhận nên lần đầu bị chặn: vào Cài đặt hệ thống → Quyền riêng tư & Bảo mật, kéo xuống cuối, bấm "Vẫn mở" (Open Anyway).

- Tỉ số nằm trên thanh menu, không có icon ở Dock. Bấm trái mở bảng, bấm phải mở menu. Giữ ⌘ rồi kéo để đổi chỗ.
- Bảng, bàn phím và cách theo dõi giống bản Windows. Không có lăn chuột đổi trận trên thanh menu.
- Thanh menu chật thì macOS tự giấu bớt mục, nhất là máy có tai thỏ. Khi đó bật "Rút gọn trên thanh menu" trong Cài đặt.
- Cài đặt lưu tại `~/Library/Application Support/NbaWidget/settings.json`, logo ở `~/Library/Caches/NbaWidget/logos`.

## Phát triển

Viết bằng Rust, gọi thẳng Win32 hoặc AppKit: không runtime, không thư viện giao diện ngoài những gì hệ điều hành có sẵn.

```bash
cargo test --lib                                        # chạy ở đâu cũng được
cargo build --release --target x86_64-pc-windows-gnu    # build được cả trên Windows lẫn Linux (cần mingw-w64)
mac/bundle.sh                                           # tạo app cho cả hai loại chip, phải chạy trên Mac
```

- `src/lib.rs` và các file nó khai báo: đọc API, nhịp cập nhật, chọn trận hiển thị, cài đặt. Không phụ thuộc hệ điều hành nên test được.
- `src/brand.rs`: hai phiên bản. Mặc định là NBA Widget có logo đội; `--features public` (hoặc `mac/bundle.sh public`) tạo **BallTaskbar**, bản để đăng công khai: tên khác, không tải logo, thay bằng nhãn màu đội.
- `src/app.rs`, `panel.rs`, `logos.rs`, `worker.rs`: trạng thái app, bảng, logo, luồng mạng. Dùng chung cho cả hai hệ.
- `src/win/`: taskbar, icon khay, cửa sổ, mạng (WinHTTP), vẽ (GDI+).
- `src/mac/`: thanh menu, cửa sổ, mạng (NSURLSession), vẽ (Core Graphics, Core Text).
- `tests/smoke.ps1`, `tests/memory.ps1`: bấm thử app thật và đo RAM, chạy trên GitHub Actions. Build lỗi nếu vượt 10 MB.
- `tests/smoke-mac.swift`: bấm thử app thật trên Mac. Phút chạy máy Mac đắt hơn nên `mac.yml` chỉ tự chạy khi sửa phần Mac; sửa phần dùng chung thì bấm chạy tay.

Dữ liệu lấy từ API không chính thức của ESPN, có thể thay đổi bất cứ lúc nào.

## Giới hạn hiện tại

Windows: chỉ hiện trên taskbar ngang của màn hình chính. Widget tự tìm chỗ trống giữa các nút và tiện ích của phần mềm khác trên taskbar và thu gọn khi chật: bỏ logo, rồi bỏ trạng thái. Chỉ khi taskbar đầy hẳn nó mới che nút.

Font chữ: [Inter](https://github.com/rsms/inter), rút gọn và nhúng sẵn trong app, theo giấy phép SIL OFL (`fonts/OFL.txt`). Con số tỉ số dùng [Bebas Neue](https://github.com/dharmatype/Bebas-Neue), cùng loại giấy phép (`fonts/OFL-BebasNeue.txt`).
