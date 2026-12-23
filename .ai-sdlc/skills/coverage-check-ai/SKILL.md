---
name: coverage-check-ai
description: Read runner coverage reports; changed-line coverage and no-drop rules; missing report is NotRun; ignore pragmas need human approval.
---
# Skill-CoverageCheck-AI
Logical suffix: -AI. Host-compatible suffix: -ai. Registry maps both names.
## Inputs
Task ID/type, permissions, exact spec/context/ADR revisions, base/current commit, profiles and accepted scope.
## Procedure
Coverage numbers come only from the trusted runner: `ai-sdlc run unit` then `ai-sdlc coverage`.
Rules: changed lines covered >= `coverage.diff_min` (80%); overall coverage may not drop more than `coverage.max_drop` (0.5 points); no report means NotRun, never Pass.
Do not add ignore pragmas (`pragma: no cover`, `istanbul ignore`, `c8 ignore`) or widen coverage excludes; if needed, ask a human reviewer.
Coverage does not prove correctness; the AC -> locked test -> Pass matrix stays the primary evidence.
If rules are draft, conflicting or missing, return Blocked; do not invent decisions.
Use project-defined tools/commands only in authorized scope. This skill grants no push/merge/deploy/data permissions.
## Outputs
Report source refs/versions, commit, executed checks, evidence refs, findings, unknowns, risks and next owner.
Return ReadyForHumanReview, Blocked or Failed; do not write human approval.
## Failure and limits
Bound work/retry to policy; stop and hand off on repeated failure. No unrelated changes.
## Verification
Use real runner output. Offline validation checks structure; trusted CI and human review establish correctness/approval.
