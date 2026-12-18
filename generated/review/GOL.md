# GOL — Go: ngôn ngữ, đồng thời và service

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack go; mọi diff có stack này.

**Lỗi, context, goroutine và tài nguyên có được xử lý đến nơi?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| GOL-01 | high | Bỏ qua error | Gán vào dấu gạch dưới; không kiểm Close khi ghi, Commit, Encode | Kiểm và bọc %w | GO01 |
| GOL-03 | high | Interface chứa nil có kiểu | Trả *MyErr nil qua kiểu error nên khác nil | Trả nil tường minh | GO01 |
| GOL-04 | high | Ghi vào map nil | panic khi struct khởi tạo zero value | make hoặc constructor | G02.01 |
| GOL-05 | high | Goroutine rò | Chờ channel không ai gửi/đóng, không nghe ctx.Done | errgroup, đường thoát rõ | GO03 |
| GOL-06 | high | Data race | Map hoặc field dùng chung, chưa chạy -race | Mutex/channel; go test -race | GO03 |
| GOL-07 | high | Panic trong goroutine làm sập process | recover ở handler không bắt được goroutine con | recover trong chính goroutine hoặc không panic | GO03 |
| GOL-08 | high | Đóng channel sai bên | Đóng hai lần, gửi vào channel đã đóng | Chỉ bên gửi đóng, sync.Once | GO03 |
| GOL-09 | high | WaitGroup.Add trong goroutine | Wait trả về trước khi Add | Add trước go | GO03 |
| GOL-10 | high | Copy mutex | Truyền struct có sync.Mutex theo giá trị | Con trỏ; go vet copylocks | GO03 |
| GOL-11 | high | Không truyền context | context.Background() giữa request | ctx là tham số đầu | GO03 |
| GOL-13 | high | HTTP client/server không timeout | http.Get, ListenAndServe trần | Client.Timeout, ReadHeaderTimeout, IdleTimeout | G09.01 |
| GOL-14 | high | Không đóng hoặc không đọc hết body/rows | Thiếu resp.Body.Close, rows.Close, rows.Err | defer sau kiểm lỗi | GO04 |
| GOL-15 | high | Transaction không rollback | return sớm giữ connection | defer tx.Rollback() sau Begin | GO04 |
| GOL-18 | high | Slice dùng chung mảng nền | append trên slice con ghi đè gốc | slices.Clone, slice[:n:n] | G02.01 |
| GOL-20 | high | JSON bỏ field im lặng | Field không export, tag sai, số lớn vào interface{} thành float64 | DisallowUnknownFields, UseNumber, validate | GO02 |
| GOL-22 | high | Không tắt êm | Không bắt SIGTERM, os.Exit/log.Fatal bỏ qua defer | signal.NotifyContext, Server.Shutdown | G11.03 |
| GOL-02 | medium | So lỗi bằng == hoặc chuỗi | Lỗi đã bọc không khớp | errors.Is/errors.As | GO01 |
| GOL-12 | medium | Quên cancel | WithTimeout không defer cancel | defer cancel() | GO03 |
| GOL-16 | medium | Pool database/sql để mặc định | MaxOpenConns không giới hạn, MaxIdleConns 2 | Đặt theo DB | G08.01 |
| GOL-17 | medium | defer trong vòng lặp | Tài nguyên giữ tới hết hàm | Tách hàm | GO03 |
| GOL-19 | medium | Biến vòng lặp trong closure | go.mod khai dưới 1.22 vẫn theo nghĩa cũ | Kiểm dòng go; tạo biến cục bộ | G02.01 |
| GOL-21 | medium | Interface khai ở phía hiện thực và quá to | Khó mock, buộc chặt | Interface nhỏ ở phía dùng | G03.01 |
| GOL-23 | medium | Build chưa phù hợp image | CGO với scratch/alpine, thiếu CA và tzdata | CGO_ENABLED=0, distroless | G11.01 |
| GOL-24 | medium | GOMAXPROCS/GOMEMLIMIT không theo container | Go trước 1.25 lấy số CPU của host | Đặt GOMEMLIMIT; automaxprocs hoặc Go 1.25 | G08.01 |
