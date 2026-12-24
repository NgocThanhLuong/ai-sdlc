---
name: adr-ai
description: Write or update an architecture decision record as a draft for a person to decide. Use when a change picks between designs, changes a contract or data ownership, or is hard to undo.
---
# Skill-ADR-AI
Logical suffix: -AI. Host-compatible suffix: -ai. Registry maps both names.
## Inputs
The decision to take, the forces (requirements, constraints), existing ADRs on the topic and evidence such as a spike.
## Procedure
1. Read the existing ADRs; supersede one with a new record instead of rewriting an accepted one.
2. Start from `.ai-sdlc/templates/ops/adr.md`: context, at least two real options with their costs, the proposed decision, consequences, how to reverse it.
3. Cite code (`path:line` at a commit), measurements or documents for each claim; mark the rest **(inferred)**.
## Outputs
The record with status Draft or Proposed, the open questions and who must decide. Return ReadyForHumanReview or Blocked.
## Failure and limits
Never set Accepted. One decision per record. Missing evidence is written down as missing.
## Verification
A reader who was not in the conversation understands the choice and what would change it.
