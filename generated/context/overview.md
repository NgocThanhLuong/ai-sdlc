# Hủy đơn hàng — ví dụ minh họa

Source hash: `21f4ca40a2a6db5d9cbcbd7061390761a34d81241b29a69607be3ad890ae3cc8`.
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
