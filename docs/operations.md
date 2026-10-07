# SA, tracing và maintenance
## SA
Solution Architect owns significant boundary, contract, NFR, capacity/security and architecture decisions.
AI drafts alternatives/ADR/impact/conformance reports; humans select trade-offs and review exceptions.
Accepted ADRs keep historical context; a new decision supersedes rather than rewrites the old rationale.
Small changes compliant with accepted blueprints do not automatically require a new SA gate.

## Trace links
Runtime: incident/error → trace/span + service/version + environment → release.
Release: artifact digest + code commit + config/migration refs → PR.
Development: PR → task/workflow run → exact context/requirement/ADR + skill/model/tool versions → evidence.
Capture actions/tool output and artifacts, not hidden reasoning. Preserve redaction/access/retention policy.
MQ/background jobs require appropriate propagation/links; sampling/retention gaps may prevent full reconstruction.
OpenTelemetry correlation provides runtime linkage; release/spec mapping needs the project's registry.

## Incident workflow
Resolve exact failing release/config first; compare changes and telemetry; list hypotheses with evidence.
Reproduce safely in controlled environment using scrubbed data. Record unknowns and sampling gaps.
Then choose mitigation, bugfix or authorized hotfix; verify causal fix and update regression/runbook/debt.

## Debt ledger
Detected → Triaged → Planned → Remediating → Verifying → Reviewed → Closed.
Deferred/AcceptedRisk has reason and review date. Closed has acceptance evidence and independent reviewer.
Include source, affected artifacts, owner, risk, priority and scope.
Accepted trade-offs are not automatic defects. Keep remediation separate from unrelated feature/hotfix work.
AI may create scoped tasks/patches/PRs under configured permissions; automation budgets/retries/stop conditions apply.
This starter validates records; it does not run a scheduled agent or close debt autonomously.

## Promotion record
Source/target environment; candidate/release; artifact digest; commit; config and migration refs; previous-env evidence; sign-offs; rollout/recovery; monitor owner.
No rebuild simply to switch environment. Changed code needs new candidate verification.
App rollback is not DB rollback; expand/contract and forward-fix where appropriate.

