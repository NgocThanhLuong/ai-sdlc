---
name: frontend-design-ai
description: Component architecture, state, routing and data flow traced to AC IDs; accessibility WCAG 2.1 AA and responsive behavior explicit.
---
# Skill-FrontendDesign-AI
Logical suffix: -AI. Host-compatible suffix: -ai. Registry maps both names.
## Inputs
Task ID/type, permissions, exact spec/context/ADR revisions, base/current commit, profiles and accepted scope.
## Procedure
Describe component tree, state ownership, data fetching and caching, routing, error and loading handling.
Trace components to AC IDs. Accessibility target WCAG 2.1 AA: keyboard, focus, labels, contrast. Responsive breakpoints explicit.
Write artifacts to `.ai-sdlc/specs/<REQ>/design/frontend.md`.
If rules are draft, conflicting or missing, return Blocked; do not invent decisions.
Use project-defined tools/commands only in authorized scope. This skill grants no push/merge/deploy/data permissions.
## Outputs
Report source refs/versions, commit, executed checks, evidence refs, findings, unknowns, risks and next owner.
Return ReadyForHumanReview, Blocked or Failed; do not write human approval.
## Failure and limits
Bound work/retry to policy; stop and hand off on repeated failure. No unrelated changes.
## Verification
Use real runner output. Offline validation checks structure; trusted CI and human review establish correctness/approval.
