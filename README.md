# NBAwidget

Tỉ số NBA trực tiếp trên taskbar Windows 10/11.

## Dùng thử

Tải `NbaWidget-win-x64` từ lần chạy mới nhất trong tab **Actions**, giải nén rồi chạy `NbaWidget.exe` (không cần cài .NET).
File chưa ký số nên SmartScreen có thể cảnh báo.

- Lăn chuột hoặc bấm trái: đổi trận. Widget tự chuyển sau 8 giây.
- Bấm phải (widget hoặc icon khay): ẩn/hiện, làm mới, thoát.
- Chữ mờ đi nghĩa là đang mất kết nối và tỉ số có thể đã cũ.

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

Chỉ hiện trên taskbar ngang của màn hình chính. Widget nằm đè lên taskbar nên có thể che nút ứng dụng khi mở nhiều cửa sổ.
