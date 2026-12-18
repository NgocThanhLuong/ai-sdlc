# JSL — JavaScript và TypeScript: ngôn ngữ, kiểu, bất đồng bộ

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack typescript-node; mọi diff có stack này.

**Kiểu lúc biên dịch có đúng với dữ liệu lúc chạy, và mọi promise có người chờ?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| JSL-01 | high | Ép kiểu che dữ liệu sai | as X, as any, dấu ! trên dữ liệu API, JSON.parse, localStorage | Validate bằng schema lúc chạy | T01 |
| JSL-03 | high | Promise không ai chờ | async trong forEach, event handler, thiếu return | for...of await; rule no-floating-promises | T03 |
| JSL-04 | high | Promise.all bỏ kết quả khi một cái lỗi | Phần còn lại vẫn chạy ngầm | allSettled hoặc AbortController | T03 |
| JSL-05 | high | Promise.all không trần | map hàng nghìn phần tử gọi mạng | Giới hạn concurrency | G08.01 |
| JSL-06 | high | fetch không kiểm response.ok và không timeout | 4xx/5xx vẫn đi tiếp, treo vô hạn | Kiểm ok; AbortSignal.timeout | T03 |
| JSL-12 | high | Số lớn hơn 2^53 | ID hoặc tiền đi qua number | Chuỗi hoặc BigInt | G02.01 |
| JSL-16 | high | Prototype pollution (CWE-1321) | Merge sâu object từ request, khóa __proto__ | Allowlist khóa, Map, Object.create(null) | G05.02 |
| JSL-02 | medium | any lan rộng | Tham số, kết quả hàm, catch là any | unknown rồi thu hẹp | T05 |
| JSL-07 | medium | return promise trong try không await | catch ở đây không bắt được lỗi | return await trong try | T03 |
| JSL-08 | medium | Nhầm ?? với toán tử or | 0, chuỗi rỗng, false bị thay bằng mặc định | Dùng ?? | G02.01 |
| JSL-09 | medium | So sánh == hoặc kiểm NaN sai | "0" == false, x === NaN | ===, Number.isNaN | G02.01 |
| JSL-10 | medium | parseInt/Number parse ngầm | parseInt("12abc") là 12, Number("") là 0 | Validate chuỗi trước | G02.01 |
| JSL-11 | medium | sort() mặc định so theo chuỗi | [10, 9, 1].sort() cho 1, 10, 9; sort sửa mảng gốc | Hàm so sánh; toSorted | G02.01 |
| JSL-13 | medium | Date và tháng bắt đầu từ 0 | new Date("2026-01-02") là UTC, dạng có giờ là local | Thư viện/Temporal, kèm zone | G02.01 |
| JSL-14 | medium | switch trên union không vét cạn | Thêm thành viên mà không báo lỗi biên dịch | Gán never ở default | T05 |
| JSL-15 | medium | Nới tsconfig hoặc ts-ignore | Tắt strict, noUncheckedIndexedAccess, skip không lý do | Sửa kiểu; ts-expect-error kèm lý do | T05 |
| JSL-17 | medium | Spread chỉ copy nông | Sửa object lồng làm đổi state gốc | Copy đúng tầng hoặc structuredClone | G02.01 |
| JSL-18 | medium | this bị mất | Truyền obj.method làm callback | Arrow hoặc bind | G02.01 |
