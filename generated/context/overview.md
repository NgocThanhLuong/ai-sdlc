# Hủy đơn hàng — ví dụ minh họa

Source hash: `8804c974c7f5e6af6ee1d0f04517ba0776542cb94387cdcfa4fd6cc0ffdb34ff`.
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
