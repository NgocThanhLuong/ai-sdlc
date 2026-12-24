---
name: spike-ai
description: Answer a technical question with options, a sandbox prototype and measurements, then draft an ADR and a knowledge page. Use before choosing a library, design or approach nobody here has proven.
---
# Skill-Spike-AI
Logical suffix: -AI. Host-compatible suffix: -ai. Registry maps both names.
## Inputs
The question, what decision waits for it, constraints (stack, licence, latency, cost) and a time box. Missing question or decision: return Blocked.
## Procedure
1. Restate the question so that it can be answered by evidence, and name how each option will be judged, before trying any.
2. Collect options, including "keep what we have". Read the code first (`aisdlc research code`), then official documentation (`aisdlc research docs`), then dependency risk (`aisdlc research deps --licenses`).
3. Prototype only the doubtful part, outside the product code, in a sandbox (`aisdlc run --sandbox`). A prototype is thrown away; it is never merged.
4. Measure with the same input for every option (`aisdlc bench`, `aisdlc http load`, `aisdlc profile`). Keep the commands and raw results.
5. Write the ADR draft from `.ai-sdlc/templates/ops/adr.md` and one knowledge page with the question, options, results and sources.
## Outputs
Mark every statement as verified (with its command, file or URL and date) or **(inferred)**. Return ReadyForHumanReview, Blocked or Failed; the decision belongs to a person, the ADR stays Draft.
## Failure and limits
Stop at the time box and report what is still unknown. No production data, credentials or push. An option that could not be tried is "not tried", never "worse".
## Verification
Another person can rerun the recorded commands on the recorded commit and get comparable numbers.
