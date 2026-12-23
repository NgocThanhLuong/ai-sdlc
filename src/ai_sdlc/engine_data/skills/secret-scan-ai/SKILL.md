---
name: secret-scan-ai
description: Scan staged/diff/history with the configured scanner, never verify secrets over the network by default, never print values, rotation guidance.
---
# Skill-SecretScan-AI
Logical suffix: -AI. Host-compatible suffix: -ai. Registry maps both names.
## Inputs
Task ID/type, permissions, exact spec/context/ADR revisions, base/current commit, profiles and accepted scope.
## Procedure
Run `ai-sdlc scan` (staged in pre-commit, PR diff in CI, full history weekly). Scanner: `secret_scan.scanner` (Betterleaks; Gitleaks if the project has it; built-in patterns as fallback).
Never send found secrets to a provider API for verification unless a human enabled it. Never print secret values; report location, rule and fingerprint only.
A real secret means: stop, tell the user to rotate it, and store the new value with `ai-sdlc secret set <name>` (run by the user). Rewriting git history is a human action.
Never add entries to the scanner allowlist yourself.
If rules are draft, conflicting or missing, return Blocked; do not invent decisions.
Use project-defined tools/commands only in authorized scope. This skill grants no push/merge/deploy/data permissions.
## Outputs
Report source refs/versions, commit, executed checks, evidence refs, findings, unknowns, risks and next owner.
Return ReadyForHumanReview, Blocked or Failed; do not write human approval.
## Failure and limits
Bound work/retry to policy; stop and hand off on repeated failure. No unrelated changes.
## Verification
Use real runner output. Offline validation checks structure; trusted CI and human review establish correctness/approval.
