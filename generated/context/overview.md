# Hủy đơn hàng — ví dụ minh họa

Source hash: `a5ec0d702af1cbe7c337100971133999cac869e8a1afefe58cdfa134ae0af5fc`.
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
