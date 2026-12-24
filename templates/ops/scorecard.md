# Delivery scorecard

Fill one row per ISO week or per release. Leave a cell empty when there is no source for it.

| Column | Definition | Source | Filled by |
|---|---|---|---|
| `week` | ISO week of the commits | git | `sdlc.py metrics` |
| `merges` | Merge commits on the integration branch | git | `sdlc.py metrics` |
| `hotfix_merges` | Merge commits with `hotfix/` in the subject (proxy) | git | `sdlc.py metrics` |
| `reverts` | Commits whose subject starts with `Revert` (proxy) | git | `sdlc.py metrics` |
| `fix_commits` | Commits whose subject starts with `fix`, `bugfix` or `hotfix` (proxy) | git | `sdlc.py metrics` |
| `revert_rate` | `reverts / merges`; only sees defects that were reverted | git | `sdlc.py metrics` |
| `releases`, `failed_releases` | Releases; releases that needed rollback, hotfix or a flag off | release records | person |
| `escaped_defects` | Defects users saw in production, by severity | incident tracker | person |
| `mttr_minutes` | Mean time from detection to recovery | incident timeline | person |
| `ai_prs`, `ai_pr_rework` | AI-assisted merge requests; those needing real rework after review | merge requests | person |
| `notes` | Where each manual number came from | | person |
