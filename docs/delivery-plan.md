# Kế hoạch và trạng thái hoàn thiện AI SDLC

Phiên bản 0.3 · Ledger chính thức: `.ai-sdlc/delivery.json`. Implementation, verification và live acceptance được theo dõi riêng. FixtureVerified xác nhận hành vi kiểm thử, không xác nhận tích hợp production. GitHub-hosted quality, PostgreSQL, browser, sandbox và packaged Hub đã đạt tại candidate `977d382083e81356ed2edf5c0b6e93009e998adc`; bằng chứng tại `docs/ci-evidence.json`.

| ID | Công việc | Trạng thái | Implementation / verification |
|---|---|---|---|
| D01 | BA-AI/SA-AI/QA-AI runtime | ImplementedFixtureVerified | `.ai-sdlc/roles.json`, `hub/role_worker.py`, `hub/platform.py`, `docs/role-runtime.md`, `tests/test_platform.py`, `tests/test_extended_execution.py` |
| D02 | Executable domain and architecture probes | ImplementedFixtureVerified | `hub/contracts.py`, `tests/test_extended_execution.py` |
| D03 | Incident/RCA state machine | ImplementedFixtureVerified | `hub/platform.py`, `docs/operations.md`, `tests/test_platform.py` |
| D04 | Telemetry ingestion | ImplementedFixtureVerified | `hub/platform.py`, `tests/test_platform.py` |
| D05 | Search/retrieval | ImplementedFixtureVerified | `hub/platform.py`, `docs/role-runtime.md`, `tests/test_platform.py` |
| D06 | GitHub full pagination | ImplementedFixtureVerified | `hub/connectors/github.py`, `tests/test_extended_execution.py` |
| D07 | Approved PR writes | ImplementedFixtureVerified | `hub/integrations.py`, `hub/platform.py`, `tests/test_platform.py` |
| D08 | Trusted CI evidence mapping | ImplementedFixtureVerified | `hub/integrations.py`, `config/integrations.example.json`, `tests/test_platform.py` |
| D09 | Evidence signatures/audit integrity | ImplementedFixtureVerified | `hub/provenance.py`, `hub/store.py`, `tests/test_platform.py` |
| D10 | Provider budget controls | ImplementedFixtureVerified | `hub/platform.py`, `hub/worker.py`, `hub/role_worker.py`, `tests/test_platform.py`, `tests/test_extended_execution.py` |
| D11 | Workspace provisioning/worker pools | ImplementedCIVerified | `hub/pool.py`, `hub/sandbox.py`, `tests/test_extended_execution.py`, `tests/integration_sandbox.py`, `docs/ci-evidence.json` |
| D12 | Production identity | ImplementedFixtureVerified | `hub/security.py`, `config/identity.example.json`, `tests/test_platform.py` |
| D13 | Secret management/rate limits/TLS | ImplementedFixtureVerified | `hub/security.py`, `deploy/compose.production.yaml`, `deploy/nginx.conf.example`, `tests/test_platform.py` |
| D14 | PostgreSQL/migrations/backups | ImplementedCIVerified | `hub/postgres.py`, `hub/migrate.py`, `hub/backup.py`, `tests/test_postgres.py`, `tests/test_migrations.py`, `tests/test_platform.py`, `docs/ci-evidence.json` |
| D15 | Deployment package | PackagedCIVerifiedPendingTargetAcceptance | `Dockerfile`, `deploy/kubernetes.yaml`, `deploy/worker-isolation.yaml`, `docs/production.md`, `tests/integration_deployment.py`, `docs/ci-evidence.json` |
| D16 | Visual/responsive/accessibility | ImplementedCIVerified | `hub/static/app.js`, `hub/static/style.css`, `docs/hub-demo.html`, `tests/browser_smoke.py`, `docs/ci-evidence.json` |
| D17 | Live pilot acceptance | BlockedExternal | `docs/production.md` |
| D18 | Production protection/verification | BlockedExternal | `docs/production.md`, `deploy/compose.production.yaml` |
| D19 | Hub direct preview | BlockedExternal | `.devcontainer/devcontainer.json`, `deploy/compose.demo.yaml`, `docs/hub-demo.html`, `tests/browser_smoke.py` |
| D20 | Debt/docs automatic follow-up | ImplementedFixtureVerified | `hub/platform.py`, `hub/pool.py`, `docs/operations.md`, `tests/test_platform.py`, `tests/test_hub.py` |

## Điều kiện nghiệm thu

**D01** — Role snapshot, ordered outputs, lease, independent acceptance

**D02** — Reviewed adapter returns observed case results; zero-test rejects

**D03** — Release correlation, hypotheses, mitigation, verified resolution, independent closure

**D04** — Scoped redacted span metadata; trace/release/incident lookup

**D05** — Exact IDs first, scoped ranking, version/status/source citations

**D06** — All pages processed in bounded batches; cap failures explicit

**D07** — Accepted exact commit/context; reviewer authorization; durable reservation/recovery. Dependencies: Project GitHub App credential and already published candidate branch

**D08** — Server-side fetched required checks match exact commit, trusted App and success. Dependencies: Required CI App IDs/check names and integration credentials

**D09** — Digest/signature verification, chained events and external anchors. Dependencies: Independent external audit anchor store and signing key retention

**D10** — Atomic reservation, conservative accounting and manual recovery. Dependencies: Provider usage/billing acceptance; quota is conservative tokens, not money

**D11** — Detached isolated checkout, fair project selection, bounded parallel workers. Dependencies: Approved immutable runner image and provisioned project repositories

**D12** — OIDC-provider token introspection, issuer/audience/expiry and explicit grants. Dependencies: Target IdP application and explicit identity grants

**D13** — Mounted secrets, bounded authenticated traffic, TLS ingress config. Dependencies: Mounted secret store and target TLS/ingress security acceptance

**D14** — Portable transactional store, schema versions, restore/integrity checks and CI integration. Dependencies: Target PostgreSQL capacity, recovery-time/retention/PITR acceptance

**D15** — Non-root/read-only containers, isolation policy, manifests and rollback runbook. Dependencies: Deployment target, immutable images, dependency lock/SBOM/security approval

**D16** — UI role runs/RCA/search/evidence/budgets; keyboard/focus/empty/error states. Dependencies: Manual accessibility/visual acceptance

**D17** — Real business task with configured model/CI/runners and independent acceptance. Dependencies: Real business project, approved provider/model key/data egress, runner commands, independent reviewer

**D18** — Repository/deployment enforcement, IdP/vault/TLS and security acceptance in target environment. Dependencies: IdP/vault/TLS, branch/environment enforcement capability, deployment/security reviewer

**D19** — Running deployed backend and browser acceptance on reachable URL. Dependencies: Running hosting target/domain or Codespaces forwarded URL

**D20** — Scheduled drift/debt discovery linked to remediation and reviewed closure
