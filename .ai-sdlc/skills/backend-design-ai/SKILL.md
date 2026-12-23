---
name: backend-design-ai
description: Contract-first API/data/event design traced to AC IDs; errors, idempotency, pagination, versioning, security and migration explicit.
---
# Skill-BackendDesign-AI
Logical suffix: -AI. Host-compatible suffix: -ai. Registry maps both names.
## Inputs
Task ID/type, permissions, exact spec/context/ADR revisions, base/current commit, profiles and accepted scope.
## Procedure
Design contract first: endpoints/messages, request and response schemas, error model, status codes, idempotency, pagination, versioning.
Trace every endpoint or event to AC IDs; every AC maps to at least one contract element.
State data model changes, migrations and rollback, consistency and concurrency strategy, security (authn/authz, input validation) and observability.
Write artifacts to `.ai-sdlc/specs/<REQ>/design/backend.md` (and OpenAPI if the project uses it).
If rules are draft, conflicting or missing, return Blocked; do not invent decisions.
Use project-defined tools/commands only in authorized scope. This skill grants no push/merge/deploy/data permissions.
## Outputs
Report source refs/versions, commit, executed checks, evidence refs, findings, unknowns, risks and next owner.
Return ReadyForHumanReview, Blocked or Failed; do not write human approval.
## Failure and limits
Bound work/retry to policy; stop and hand off on repeated failure. No unrelated changes.
## Verification
Use real runner output. Offline validation checks structure; trusted CI and human review establish correctness/approval.
