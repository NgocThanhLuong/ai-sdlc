---
name: test-verification-ai
description: Select stack profile. Tests from approved rules, regression and integration by impact. Record command, discovered/executed/skipped/failed and commit.
---
# Skill-TestVerification-AI
Logical suffix: -AI. Host-compatible suffix: -ai. Registry maps both names.
## Inputs
Task ID/type, permissions, exact spec/context/ADR revisions, base/current commit, profiles and accepted scope.
## Procedure
Select stack profile. Tests from approved rules, regression and integration by impact. Record command, discovered/executed/skipped/failed and commit.
Read canonical context and generated AI checklist for all affected profiles.
If rules are draft, conflicting or missing, return Blocked; do not invent decisions.
Use project-defined tools/commands only in authorized scope. This skill grants no push/merge/deploy/data permissions.
## Outputs
Report source refs/versions, commit, executed checks, evidence refs, findings, unknowns, risks and next owner.
Return ReadyForHumanReview, Blocked or Failed; do not write human approval.
## Failure and limits
Bound work/retry to policy; stop and hand off on repeated failure. No unrelated changes. Prod evidence follows access/redaction policy.
## Verification
Use real runner output. Offline validation checks structure; trusted CI and human review establish correctness/approval.

