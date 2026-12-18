# Hủy đơn hàng — ví dụ minh họa

Source hash: `531da4bc4eac46708c9798f384ac06b072f50a6a1a5e558a3b1248f520c6e5a2`.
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
