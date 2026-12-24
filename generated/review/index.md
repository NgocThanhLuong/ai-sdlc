# Danh mục lỗi khi review code

Generated from canonical sources. Source hash: `4f69fd66d781badcb458dd56ab5fe7986506abd149242fb898a80296f02db6b2`.
Policy status: proposed.

Chọn category cho một lần update: `python3 scripts/sdlc.py review-plan`.

## Mức độ

- **critical**: Mất/lộ dữ liệu, chiếm quyền, sai tiền, hỏng không phục hồi, hoặc bằng chứng giả. Chặn merge.
- **high**: Sai hành vi hoặc sập trong tình huống thực tế có thể xảy ra. Chặn merge.
- **medium**: Rủi ro có điều kiện hoặc làm việc sửa sau này dễ sai. Sửa, hoặc ghi lý do và nơi theo dõi.
- **low**: Cải thiện nhỏ, không chặn.

## Category

| ID | Category | Áp dụng | Số lỗi |
|---|---|---|---|
| [REQ](REQ.md) | Yêu cầu và phạm vi thay đổi | mọi lần update | 12 |
| [COR](COR.md) | Logic và tính đúng đắn | mọi lần update | 24 |
| [ERR](ERR.md) | Xử lý lỗi | mọi lần update | 14 |
| [DES](DES.md) | Thiết kế và kiến trúc | mọi lần update | 13 |
| [MNT](MNT.md) | Dễ đọc và bảo trì | mọi lần update | 14 |
| [SEC](SEC.md) | Bảo mật | mọi lần update | 23 |
| [PRV](PRV.md) | Bí mật và dữ liệu cá nhân | mọi lần update | 11 |
| [TST](TST.md) | Kiểm thử | mọi lần update | 15 |
| [OBS](OBS.md) | Log và quan sát | mọi lần update | 10 |
| [AIC](AIC.md) | Lỗi đặc trưng của code do AI viết | mọi lần update | 14 |
| [DOC](DOC.md) | Tài liệu và nợ kỹ thuật | mọi lần update | 8 |
| [API](API.md) | Hợp đồng API | khi diff chạm tới; impact: api | 14 |
| [EVT](EVT.md) | Event, queue và webhook | khi diff chạm tới; impact: events | 11 |
| [WFL](WFL.md) | Workflow bền vững và tác vụ nền | khi diff chạm tới | 12 |
| [CNC](CNC.md) | Đồng thời | khi diff chạm tới; impact: writes | 11 |
| [DAT](DAT.md) | Dữ liệu và transaction | khi diff chạm tới; impact: db, writes | 14 |
| [MIG](MIG.md) | Migration | khi diff chạm tới; impact: migration | 11 |
| [PER](PER.md) | Hiệu năng và tài nguyên | khi diff chạm tới; impact: performance | 11 |
| [RES](RES.md) | Gọi dịch vụ ngoài và chịu lỗi | khi diff chạm tới; impact: external | 12 |
| [CFG](CFG.md) | Cấu hình và biến môi trường | khi diff chạm tới | 9 |
| [DEP](DEP.md) | Dependency và build | khi diff chạm tới | 10 |
| [UI](UI.md) | Giao diện và trải nghiệm | khi diff chạm tới | 16 |
| [LLM](LLM.md) | Tính năng dùng LLM và sinh nội dung | khi diff chạm tới; impact: external | 12 |
| [FIL](FIL.md) | File, upload và xử lý media | khi diff chạm tới | 13 |
| [JVL](JVL.md) | Java: ngôn ngữ và thư viện chuẩn | stack java-spring; mọi diff có stack này | 22 |
| [JVC](JVC.md) | Java: đồng thời và JVM | stack java-spring; khi diff chạm tới | 18 |
| [SPC](SPC.md) | Spring Core và Boot | stack java-spring; mọi diff có stack này | 20 |
| [SPW](SPW.md) | Spring MVC, WebFlux và JSON | stack java-spring; khi diff chạm tới; impact: api | 18 |
| [SPS](SPS.md) | Spring Security | stack java-spring; khi diff chạm tới | 17 |
| [SPT](SPT.md) | Spring transaction | stack java-spring; khi diff chạm tới; impact: writes | 14 |
| [SPD](SPD.md) | Spring Data JPA, Hibernate, JDBC và Flyway | stack java-spring; khi diff chạm tới; impact: db | 24 |
| [SPM](SPM.md) | Spring Kafka, RabbitMQ và tích hợp message | stack java-spring; khi diff chạm tới; impact: events | 14 |
| [SPX](SPX.md) | Spring cache, async, lịch, HTTP client và resilience | stack java-spring; khi diff chạm tới; impact: external | 16 |
| [SPO](SPO.md) | Spring Boot khi vận hành | stack java-spring; khi diff chạm tới; impact: operations | 12 |
| [SPQ](SPQ.md) | Test và build Java | stack java-spring; khi diff chạm tới | 13 |
| [JSL](JSL.md) | JavaScript và TypeScript: ngôn ngữ, kiểu, bất đồng bộ | stack typescript-node; mọi diff có stack này | 18 |
| [NOD](NOD.md) | Node.js phía server | stack typescript-node; khi diff chạm tới | 14 |
| [RCT](RCT.md) | React và frontend build | stack typescript-node; khi diff chạm tới | 16 |
| [PYL](PYL.md) | Python: ngôn ngữ và runtime | stack python-fastapi; mọi diff có stack này | 18 |
| [PYF](PYF.md) | FastAPI, Pydantic và asyncio | stack python-fastapi; khi diff chạm tới | 15 |
| [PYD](PYD.md) | Python: dữ liệu, test và đóng gói | stack python-fastapi; khi diff chạm tới | 13 |
| [GOL](GOL.md) | Go: ngôn ngữ, đồng thời và service | stack go; mọi diff có stack này | 24 |
| [CCP](CCP.md) | C và C++: bộ nhớ, undefined behavior và build | stack c-cpp; mọi diff có stack này | 26 |
| [NET](NET.md) | C# và ASP.NET Core | stack csharp-aspnet; mọi diff có stack này | 11 |
| [RST](RST.md) | Rust | stack rust; mọi diff có stack này | 10 |
| [DKR](DKR.md) | Docker image và Compose | khi diff chạm tới; impact: operations | 18 |
| [K8S](K8S.md) | Kubernetes và Helm | khi diff chạm tới; impact: operations | 20 |
| [IAC](IAC.md) | Terraform, cloud và IAM | khi diff chạm tới; impact: operations | 15 |
| [NWK](NWK.md) | Mạng, DNS, TLS, proxy và load balancer | khi diff chạm tới; impact: operations | 14 |
| [CIC](CIC.md) | CI/CD pipeline | khi diff chạm tới; impact: release | 14 |
| [DPL](DPL.md) | Chiến lược triển khai, phát hành và phục hồi | khi diff chạm tới; impact: release | 13 |
| [DBO](DBO.md) | Vận hành cơ sở dữ liệu, cache và lưu trữ | khi diff chạm tới; impact: operations | 13 |
| [SHL](SHL.md) | Shell, PowerShell và script vận hành | khi diff chạm tới; impact: operations | 12 |
| [SWF](SWF.md) | Swift: ngôn ngữ, đồng thời và bộ nhớ | stack swift; mọi diff có stack này | 14 |
| [APL](APL.md) | SwiftUI, AppKit và nền tảng Apple | stack swift; khi diff chạm tới | 13 |

Tổng: 813 lỗi trong 55 category.
