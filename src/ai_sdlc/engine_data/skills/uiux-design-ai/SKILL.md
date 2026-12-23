---
name: uiux-design-ai
description: User flows, screens and states (empty/loading/error) traced to AC IDs; accessibility and copy reviewed by the UI/UX owner.
---
# Skill-UIUXDesign-AI
Logical suffix: -AI. Host-compatible suffix: -ai. Registry maps both names.
## Inputs
Task ID/type, permissions, exact spec/context/ADR revisions, base/current commit, profiles and accepted scope.
## Procedure
Map user flows and screens to AC IDs, including empty, loading, error and permission-denied states.
Specify copy, accessibility (contrast, focus order, screen reader names) and responsive behaviour.
The UI/UX owner (`approvers.plan_uiux`) must approve the Plan gate when impacts include `ui`.
Write artifacts to `.ai-sdlc/specs/<REQ>/design/uiux.md`.
If rules are draft, conflicting or missing, return Blocked; do not invent decisions.
Use project-defined tools/commands only in authorized scope. This skill grants no push/merge/deploy/data permissions.
## Outputs
Report source refs/versions, commit, executed checks, evidence refs, findings, unknowns, risks and next owner.
Return ReadyForHumanReview, Blocked or Failed; do not write human approval.
## Failure and limits
Bound work/retry to policy; stop and hand off on repeated failure. No unrelated changes.
## Verification
Use real runner output. Offline validation checks structure; trusted CI and human review establish correctness/approval.
