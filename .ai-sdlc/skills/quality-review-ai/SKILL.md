---
name: quality-review-ai
description: Run independent reviewers on the current change, fix what they prove and stop after at most three rounds. Use before handing a change over for merge.
---
# Skill-QualityReview-AI
Logical suffix: -AI. Host-compatible suffix: -ai. Registry maps both names.
## Inputs
The diff (base and head, or working tree), requirement or acceptance criteria, and the declared checks.
## Procedure (at most 3 rounds)
1. `python scripts/sdlc.py review-plan` selects the categories for this diff.
2. Give each reviewer only facts (requirement, diff, checklist), never your conclusion that the change is right. Always: code-reviewer and risk-qa. Add integration-reviewer, security-reviewer, performance-reviewer for contracts or other services, authentication, authorization or data, and hot paths.
3. Record every finding with severity, `path:line`, description and the missing test. A finding without `path:line` is a question.
4. Fix one class of findings at a time, highest severity first. Fix the cause; never weaken or delete a test to pass. Re-run the checks and send only the changed scope back.
5. Stop after round 3. Open blocker or high findings go to a person; never waive them.
6. Finish with `python scripts/sdlc.py gate run`, then `gate stamp-review --summary "<what was and was not reviewed>"`, then `gate`.
## Outputs
Findings with status, rounds used, what was not reviewed. Return ReadyForHumanReview, Blocked or Failed.
## Failure and limits
The stamp only binds the review to this code; it is not an approval. Only a person accepts a medium finding.
## Verification
`python scripts/sdlc.py gate` passes on the final code.
