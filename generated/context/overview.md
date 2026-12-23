# Hủy đơn hàng — ví dụ minh họa

Source hash: `352e5ce969d1cc85d318eaa17635268eba6d829bafb95d5ab82eb4ae0c6790c4`.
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
