---
name: recover-control-ai
description: Audit a codebase that was generated or changed faster than it was understood, rank the production risks and propose small remediation tickets. Use when the team no longer trusts or cannot explain a service.
---
# Skill-RecoverControl-AI
Logical suffix: -AI. Host-compatible suffix: -ai. Registry maps both names.
## Inputs
Service or module in scope, the base commit, known incidents and who owns it. No owner: say so and continue read-only.
## Procedure
1. Inventory architecture, business-critical user journeys, integrations, quality checks, security boundaries, observed incidents and the release process.
2. Record the current baseline: which declared checks run, what they report, what has no check at all. Characterize critical behaviour with tests before proposing to change it.
3. Rank risks by severity, blast radius and reversibility.
4. Propose small staged tickets, each with an owner, acceptance criteria and a way back. Add the CI gate, monitoring and rollback steps each stage needs.
## Outputs
A ledger of findings, each marked verified (`path:line`, command and result) or assumed, plus the tickets in order. Return ReadyForHumanReview, Blocked or Failed.
## Failure and limits
Do not refactor while auditing. Do not call a journey safe because a test exists; say what the test checks. No push, deploy or data access beyond the task.
## Verification
A reviewer can follow every finding to its source. Recovery rules: `.ai-sdlc/templates/ops/recovery.md`.
