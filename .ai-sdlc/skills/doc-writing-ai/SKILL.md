---
name: doc-writing-ai
description: Write docs for a named reader: conclusion first, short sentences, tables only for comparison, consistent glossary, project language with English technical terms.
---
# Skill-DocWriting-AI
Logical suffix: -AI. Host-compatible suffix: -ai. Registry maps both names.
## Inputs
Task ID/type, permissions, exact spec/context/ADR revisions, base/current commit, profiles and accepted scope.
## Procedure
Name the reader and what they must do after reading. Put the conclusion first.
Short sentences, one idea per paragraph; remove hedging and repetition.
Use tables only to compare; do not turn everything into bullets.
Explain each term on first use and follow the project glossary.
Default language follows `docs.language` (Vietnamese, technical terms kept in English).
Use the template for the document type under `.ai-sdlc/templates/`; `ai-sdlc check-docs` verifies required sections and internal links.
If rules are draft, conflicting or missing, return Blocked; do not invent decisions.
Use project-defined tools/commands only in authorized scope. This skill grants no push/merge/deploy/data permissions.
## Outputs
Report source refs/versions, commit, executed checks, evidence refs, findings, unknowns, risks and next owner.
Return ReadyForHumanReview, Blocked or Failed; do not write human approval.
## Failure and limits
Bound work/retry to policy; stop and hand off on repeated failure. No unrelated changes.
## Verification
Use real runner output. Offline validation checks structure; trusted CI and human review establish correctness/approval.
