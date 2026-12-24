# Hủy đơn hàng — ví dụ minh họa

Source hash: `4f69fd66d781badcb458dd56ab5fe7986506abd149242fb898a80296f02db6b2`.
Status: draft; revision: 1

## Purpose

Example only; not an approved business requirement

## Business rules

- BR-EXAMPLE-01: Chỉ hủy đơn PENDING.

## Acceptance

- AC-EXAMPLE-01: PENDING chuyển CANCELED
- AC-EXAMPLE-02: COMPLETED bị từ chối; dữ liệu không đổi

## Unknowns — resolve before implementation

- HTTP status/error code
- Duplicate request semantics
- Concurrent state transition strategy

Unknown or missing rules are never filled in automatically.
