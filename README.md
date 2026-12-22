# NBAwidget

Tỉ số NBA trực tiếp trên taskbar Windows 10/11.

## Dùng thử

Tải `NbaWidget-win-x64` từ lần chạy mới nhất trong tab **Actions**, giải nén rồi chạy `NbaWidget.exe` (không cần cài .NET).
File chưa ký số nên SmartScreen có thể cảnh báo.

- Bấm trái (widget hoặc icon khay): mở bảng tất cả các trận. Bấm vào một trận để ghim hoặc bỏ ghim.
- Lăn chuột: đổi trận. Widget tự chuyển sau 8 giây, ưu tiên trận đã ghim, đội yêu thích, rồi trận đang đấu.
- Bấm phải: menu ẩn/hiện, làm mới, cài đặt, thoát.
- Cài đặt: đội yêu thích, vị trí trái/phải trên taskbar, chạy cùng Windows. Lưu tại `%AppData%\NbaWidget\settings.json`.
- Chữ mờ đi nghĩa là đang mất kết nối và tỉ số có thể đã cũ.

Logo đội được tải từ ESPN một lần rồi lưu ở `%LocalAppData%\NbaWidget\logos`.

## Phát triển

Cần .NET 10 SDK.

```bash
dotnet run --project src/NbaWidget.App   # widget, chỉ chạy trên Windows
dotnet run --project src/NbaWidget.Cli   # in tỉ số ra console, chạy ở đâu cũng được
dotnet test
```

- `NbaWidget.Core`: đọc API, nhịp cập nhật, chọn trận hiển thị.
- `NbaWidget.App`: cửa sổ trên taskbar và icon khay.

Dữ liệu lấy từ API không chính thức của ESPN, có thể thay đổi bất cứ lúc nào.

## Giới hạn hiện tại

Chỉ hiện trên taskbar ngang của màn hình chính. Widget nằm đè lên taskbar nên có thể che nút ứng dụng khi mở nhiều cửa sổ; nếu vậy, thử đặt widget bên trái trong Cài đặt.
