---
name: sdd-workflow-ai
description: Run the nine SDD steps; stop at human gates; never edit locked tests; prove AC to locked test to Pass evidence before handoff.
---
# Skill-SDDWorkflow-AI
Logical suffix: -AI. Host-compatible suffix: -ai. Registry maps both names.
## Inputs
Task ID/type, permissions, exact spec/context/ADR revisions, base/current commit, profiles and accepted scope.
## Procedure
Run the nine SDD steps in order: Specify (PO gate), Clarify (PO gate), Checklist (QA gate), Plan (Tech lead gate, UI/UX owner when impact includes ui), Tasks, Analyze, Test (QA approves and locks), Implement, Converge.
Use `ai-sdlc specify`, `ai-sdlc status`, `ai-sdlc lock-tests`, `ai-sdlc run`, `ai-sdlc diff-scope`, `ai-sdlc converge`.
At each gate stop and ask the named human approver; never write, edit or forge files under `.ai-sdlc/approvals/`.
Never edit a locked test. If a locked test looks wrong, stop and report it; QA decides and re-locks.
Converge loops at most `policy.max_retry` times; then return Blocked with the failing AC and evidence.
Before reporting done, show the AC -> locked test -> Pass evidence matrix from `ai-sdlc converge`.
If rules are draft, conflicting or missing, return Blocked; do not invent decisions.
Use project-defined tools/commands only in authorized scope. This skill grants no push/merge/deploy/data permissions.
## Outputs
Report source refs/versions, commit, executed checks, evidence refs, findings, unknowns, risks and next owner.
Return ReadyForHumanReview, Blocked or Failed; do not write human approval.
## Failure and limits
Bound work/retry to policy; stop and hand off on repeated failure. No unrelated changes.
## Verification
Use real runner output. Offline validation checks structure; trusted CI and human review establish correctness/approval.
