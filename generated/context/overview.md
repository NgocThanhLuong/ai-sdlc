# Hủy đơn hàng — ví dụ minh họa

Source hash: `ba747ce0507a2b98065e34ab3b59a8755e401ad502a2aaedcc062425685c022a`.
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

This example does not invent missing HTTP/error or duplicate-request rules.
