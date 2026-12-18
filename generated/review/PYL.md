# PYL — Python: ngôn ngữ và runtime

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack python-fastapi; mọi diff có stack này.

**Kiểu động, khởi tạo mặc định và exception có được kiểm soát?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| PYL-01 | high | Tham số mặc định khả biến | def f(x=[]), dict, set, hoặc now() ở tham số | None rồi tạo bên trong; default_factory | G02.01 |
| PYL-02 | high | except trần hoặc except Exception: pass | Nuốt cả lỗi lập trình | Bắt loại cụ thể, logger.exception | G02.01 |
| PYL-03 | high | except BaseException nuốt hủy | CancelledError, KeyboardInterrupt, SystemExit bị giữ lại | except Exception; raise lại CancelledError | P03 |
| PYL-05 | high | is dùng để so giá trị | x is "a", x is 1000 | ==; is chỉ cho None | G02.01 |
| PYL-08 | high | assert dùng để kiểm đầu vào hoặc quyền | python -O bỏ assert | raise tường minh | G02.01 |
| PYL-12 | high | pickle, eval, exec, yaml.load với dữ liệu ngoài | Thực thi mã | json, safe_load, schema | G05.02 |
| PYL-13 | high | subprocess shell=True hoặc không check | Injection; lỗi bị bỏ qua | Danh sách tham số, check=True, timeout | G05.02 |
| PYL-04 | medium | Closure bắt biến vòng lặp muộn | lambda, def trong for | Tham số mặc định hoặc partial | G02.01 |
| PYL-06 | medium | Truthiness nhầm với None | if not x khi 0, "", [] là hợp lệ | is None | G02.01 |
| PYL-07 | medium | Generator/iterator dùng hai lần | Lần hai rỗng; zip cắt ngắn im lặng | list() khi cần; zip(strict=True) | G02.01 |
| PYL-09 | medium | datetime naive | utcnow(), now() không tz, trộn aware và naive | datetime.now(timezone.utc) | G02.01 |
| PYL-10 | medium | float cho tiền hoặc so == | 0.1 + 0.2 | Decimal từ chuỗi, math.isclose | G02.01 |
| PYL-11 | medium | open không chỉ encoding | Hỏng tiếng Việt trên Windows | encoding="utf-8" | G02.01 |
| PYL-14 | medium | Import có tác dụng phụ | Nạp model, kết nối, đọc env khi import | Factory/lifespan | P05 |
| PYL-15 | medium | Import vòng né bằng import trong hàm | Xuất hiện khi thêm phụ thuộc mới | Tách module chung | P05 |
| PYL-16 | medium | Type hint sai hoặc bị tắt | Trả None khi khai str, type: ignore hàng loạt | mypy/pyright cho file đổi | P05 |
| PYL-17 | medium | Sửa list/dict khi đang lặp | RuntimeError hoặc bỏ sót phần tử | Lặp trên bản sao | G02.01 |
| PYL-18 | medium | CPU nặng trong thread | GIL khiến thread không nhanh hơn | Process pool hoặc thư viện native | G08.01 |
