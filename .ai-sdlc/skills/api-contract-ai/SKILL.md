---
name: api-contract-ai
description: Change an HTTP API contract first - OpenAPI, compatibility check, mock for callers - and only then the code. Use when adding or changing an endpoint, field, status code or error.
---
# Skill-ApiContract-AI
Logical suffix: -AI. Host-compatible suffix: -ai. Registry maps both names.
## Inputs
The OpenAPI file (or the routes, when there is none yet), known callers and the accepted requirement.
## Procedure
1. Edit the contract first, following `.ai-sdlc/templates/ops/openapi-first.md`.
2. Classify the change: compatible (new optional field, new endpoint) or breaking (removed or renamed field, new required input, changed status or error). A breaking change needs a version or a deployment order, decided by a person.
3. Build a mock from the contract (`aisdlc mock from-openapi`) so callers can try it, and check real requests with an `aisdlc http` collection.
4. Implement, then compare the running API with the contract.
## Outputs
Contract diff, compatibility class, callers checked and callers not checked, test evidence. Return ReadyForHumanReview, Blocked or Failed.
## Failure and limits
Never edit the contract afterwards only to match what the code happens to return. Unknown callers are a risk to report, not a reason to assume none.
## Verification
The collection passes against the mock and against the service.
