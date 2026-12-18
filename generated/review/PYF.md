# PYF — FastAPI, Pydantic và asyncio

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack python-fastapi; khi diff chạm tới.

**Handler async có bị chặn, có dọn tài nguyên và có validate đúng?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| PYF-01 | high | Gọi đồng bộ trong async def | requests, time.sleep, subprocess.run, ORM sync, đọc file lớn | Client async, asyncio.to_thread hoặc khai def | P03 |
| PYF-02 | high | create_task không giữ tham chiếu | Task bị thu gom, lỗi không ai thấy | TaskGroup hoặc set + callback | P03 |
| PYF-03 | high | Không timeout hoặc không truyền hủy | await treo mãi; client ngắt mà việc vẫn chạy | asyncio.timeout, kiểm is_disconnected | G09.01 |
| PYF-04 | high | gather không trần và nuốt lỗi | return_exceptions=True không kiểm kết quả | Semaphore; kiểm từng kết quả | G08.01 |
| PYF-05 | high | Client/session sai vòng đời | AsyncClient mỗi request; session DB dùng chung nhiều task | lifespan; dependency yield theo request | P02 |
| PYF-06 | high | State toàn cục khi nhiều worker | Dict module-level làm cache, hàng đợi, khóa | Store ngoài hoặc buộc một worker có ghi chú | P02 |
| PYF-07 | high | BackgroundTasks cho việc quan trọng | Mất khi process restart | Queue/workflow bền vững | G09.02 |
| PYF-10 | high | Thiếu response_model | Trả dict/ORM trực tiếp lộ trường | Khai response_model | P01 |
| PYF-12 | high | Route thiếu dependency xác thực | Depends chỉ gắn ở vài route | Gắn ở router, test 401 | G05.02 |
| PYF-15 | high | Uvicorn/Gunicorn cấu hình sai | reload ở production, số worker nhân bộ nhớ model/GPU | Cấu hình theo tài nguyên, graceful timeout | G11.03 |
| PYF-08 | medium | Pydantic ép kiểu ngoài ý muốn | "1" thành 1; field lạ bị bỏ qua im lặng | strict, extra="forbid" | P01 |
| PYF-09 | medium | Lẫn API Pydantic v1/v2 | .dict(), @validator, class Config | model_dump, field_validator, ConfigDict | P01 |
| PYF-11 | medium | PATCH không dùng exclude_unset | Field không gửi bị ghi None | model_dump(exclude_unset=True) | P01 |
| PYF-13 | medium | UploadFile đọc hết vào RAM | await file.read() không giới hạn | Đọc theo khối, có trần | G08.01 |
| PYF-14 | medium | Dependency yield nuốt exception | except không raise lại | raise lại sau rollback | P02 |
