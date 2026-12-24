---
name: metrics-ai
description: Report delivery health from real sources, starting with git history. Use when asked whether quality or delivery is getting better, or to fill the scorecard.
---
# Skill-Metrics-AI
Logical suffix: -AI. Host-compatible suffix: -ai. Registry maps both names.
## Inputs
Period (start date), integration branch, and any release or incident records the team can give.
## Procedure
1. Git proxies: `python scripts/sdlc.py metrics --since YYYY-MM-DD --ref <branch>` (CSV per ISO week).
2. Fill the other columns of `.ai-sdlc/templates/ops/scorecard.md` only from a named source (release records, incident tracker, merge requests).
3. Compare with the same definitions over an earlier period before claiming a trend.
## Outputs
The table, the source of every column and the columns left empty with the reason. Return ReadyForHumanReview or Blocked.
## Failure and limits
An empty cell is better than a guess. Git numbers are proxies: they miss defects fixed forward. Never use them to rate people.
## Verification
Running the same command on the same commit gives the same numbers.
