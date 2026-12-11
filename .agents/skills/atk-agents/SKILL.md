---
name: atk-agents
description: Set up and run a project team with atk-agents, including vision, pillars, roles, traceable requirements, delegated work, independent verification and generated Claude and Codex agent files. Use when the user wants to plan a project's team or requirements, delegate work to role agents, or check what a project is missing.
---

Use `atk-agents-cli --project DIR --session ID` with JSON commands through stdin, `--command JSON` or `--file FILE`. Use MCP tools already attached to the intended project and session when available. For a stdio MCP host, launch `atk-agents-cli --mcp --project DIR --session ID`. Each session holds one team, stored under `.team/sessions/ID/`.

Batch steps when their inputs are known. Send a JSON array or use `{"commands":[...],"compact":true}` with the CLI or MCP `batch` tool. A compact assignment returns a request for its execution brief. Fetch that brief when the work is runnable. To preview a batch against the current session without saving, add `"dry_run":true`.

For long work, use `batch_submit` with a stable `id` and native `commands`. If the client times out, use `batch_status` before retrying with the same ID and commands. Use its one-based `reply` field to retrieve a saved command reply. To save multiple team edits together, include one native `batch` command as the job's sole command. If a job reports `interrupted`, check the saved team revision and receipts before deciding what to submit next.

## Starting a conversation

- Read the project’s `AGENTS.md` for its project root, team session and any required preflight checks.
- If the goal ID is known, batch `inspect` and `goal_readiness` with that `goal` and `"compact":true` on the envelope. Use `runnable`, `blocked_work` and `pending_reviews` to choose the next action. Read the execution `brief` with `work` set after identifying the matching runnable item.
- Use `checkpoint_work` with the assignment ID, `progress` and `next_action` when pausing mid-task. Include `blocker` or `context` when it affects the next step. The latest checkpoint appears in the resumed brief.
- When multiple workers can start the same item, use `claim_work` with its ID and a run-specific `worker`. The reply includes its brief. Send that worker on checkpoints, progress notes and submission. Release a stalled claim using the expected worker and an authorized role with a reason.
- If the goal is unknown or the task needs team-wide context, send `{"command":"status"}` and use targeted `inspect` as the relevant IDs become known. If there is no matching open item, assign the requested work to its responsible role. Keep unrelated items open.
- If the named team’s state is unavailable, check the project path and session ID and report what is missing. Create a fresh team when the user asks for one.
- Put trial projects, generated fixtures, logs, and fresh-agent trials under the OS temporary directory. Keep durable findings linked to work in the owning project.

## How the tool guides you

Every reply carries `gaps`: what the team is missing or has not verified. Each gap names the `rule`, the `target`, the `actor` role expected to act, the `ask` (define, derive, refine, decide, verify, review, reconcile, anticipate, split or export), the command to `submit`, and the `context` you need. Address gaps that block the current request first. Editing replies show the next gaps for the role that acted; read-only replies show counts only. Send `{"command":"help","topic":"link_document"}` (or any command name) for its exact fields and an example, and narrow `inspect` with `requirement`, `work`, `document`, `role` or `goal`. Send `{"command":"status"}` for every gap, or add `"role":"ID"` for one role's gaps.

The tool checks structure and authority. It does not write content. You derive the concept, pillars, roles and requirements from the user's intent, the gap context and the principle each gap cites. When a gap does not fit the project, `waive` it with the role that decides and a reason, rather than inventing filler.

## Setting up a team

1. Send `create_team` with `name` and `summary`. A fresh team starts with no roles, so derive its composition from the project. Use `rules` to read the available phases and rules. Use a team package only if the user asks to import one.
2. Derive 3 to 5 pillars with `set_pillar`. A pillar is short and opinionated enough to reject an idea.
3. Add roles with `set_role`. Exactly one role has no `reports_to`. Give every role a `mission` and `review_focus` questions. Proceed from the information the user supplied and ask only about decisions that materially change direction or ownership.
4. For each pillar, derive requirements with `propose_requirements`, using `by` as the proposing role. Set `owner`, `pillar` or `parent`, `priority` and `acceptance`. Prefer acceptance with `"method":"measure"` that another role can check with ATK tools, such as atk-audio measurements, atk-mesh captures or atk-ui renders.
5. Rule on proposals with `decide_requirement`, using the approver and ceremony from the live session. Use separate proposer and approver roles when the rules require it.
6. When two requirements conflict, list them in `conflicts_with` and resolve with `decide`, acting as the arbiter the gap names.
7. Run `export_agents` once the team is usable so a fresh conversation can discover it. If the user requested a first task, assign it and proceed within scope. Report material gaps and approval decisions waiting on the user.

## Growing requirements

Keep the requirement set growing from evidence, not only from the initial plan:

- **Derive**: turn a pillar into requirements for each role whose domains it touches.
- **Refine**: replace subjective wording with a measurable threshold using `update_requirement`.
- **Discover**: when work or review finds an unwritten need, propose it with `"origin":"discovered"` and cite the evidence in `rationale`.
- **Anticipate**: `phase.anticipate` gaps list what the current phase usually needs. Propose those with `topics` set to the topic ID and `"origin":"anticipated"`.

## Goals: turning a request into delegated work

When the user asks for something larger than one task, such as "concept the world", make it a goal:

1. `create_goal` with `id`, `kind`, `statement` and `by`, the role that leads it. Send `rules` to see the template's goal kinds and their deliverables, or use kind `custom`.
2. The reply and the `goal.plan` gaps list each deliverable with its owning role, its contributors, its method (`image-gen`, `atk-vector`, `atk-audio`, `atk-mesh` or `document`) and the candidate requirements.
3. Assign each deliverable with its `goal`, owning role or contributor, `task`, and accepted requirements. Set `deliverable` for a named deliverable from the goal kind. For a custom goal, define the deliverables as work items and omit `deliverable`. Waive an inapplicable named deliverable with a reason.
4. The reply's `brief` is built from that role's expertise: its mission, domains and review questions, the deliverable's definition of done, the contributors to consult, canon facts, the requirements, approved designs, references and the method's recipe. Produce the work by following the brief, acting as that role.
5. Run `goal_readiness` with `goal` set after planning to check runnable work IDs, unsettled dependencies and assignments with no eligible reviewer. Use `schedule` for parallel waves. Start the runnable work, one subagent per item acting as its role from `brief` with `work` set. Route submitted items using `pending_reviews` and refresh the schedule after acceptance.
6. When `close_blockers` is empty for an open goal, link usable outputs, record decisions, and assign supported follow-ups or record their deferral. Then `close_goal`.

Record binding facts of the setting, such as physics, environment and history, as a `canon` document. Every brief includes canon in full, so prompts and designs share one set of facts.

## Delegating work

1. `assign_work` with an `id`, the `role`, the `task` and accepted `requirements`, and `goal` and `deliverable` when it belongs to a goal. The reply contains a `brief`. Re-read it later with `{"command":"brief","work":"ID"}`. Pass that brief to a subagent for the role, using the exported agent when one exists.
2. The subagent delivers through the role's ATK tools, then sends `submit_work` with evidence for every acceptance criterion.
3. The role's manager or a requirement owner sends `review_work`. A reject returns the work to open with notes.
4. A role that did not deliver the work sends `verify` with `pass` or `fail`, evidence and notes. A failure opens a rework gap.
5. Advance the phase with `set_project` when the `phase.advance` gap appears and must-have requirements are verified.

## Design documents and product owner approval

Register every design document with `link_document`: `id`, `title`, owning `owner` role, `kind` (`file`, `url`, `atk_audio`, `atk_mesh`, `atk_ui`, `atk_vector` or `other`), `location` and the requirement IDs it `covers`. File locations are project-relative, such as `design/lore.md`. Use kind `url` for shared documents and the tool kinds for ATK sessions, such as `atk-ui:hud`. Set `"purpose":"canon"` for binding facts that every brief must include. Set `"purpose":"reference"` for inspiration, sketches, test sheets and source files: they stay linked and visible but never go through review or approval, and they do not count as a requirement's design. Leave the default purpose, `design`, for documents that decide something. Give tool-session documents a `preview`: a project-relative image exported from the session, such as `design/concepts/droids.png`. Write documents in Markdown. The viewer renders them, including tables and images referenced relative to the document, such as `![Droids](concepts/droids.png)`. Embed audio the same way, such as `![Corridor, dead](audio/corridor-dead.wav)`, to get a player. An embedded image with a same-named recording beside it, such as a spectrogram, shows as a player with the image behind a toggle. Raw HTML is shown as text.

1. The owner writes the document. When a design question is open, present options and record which ones the requirements and constraints rule out.
2. A role other than the owner sends `review_document` with `accept` or `reject` and notes. Rejected documents return to draft.
3. Reviewed documents wait for the product owner, who is the user. Present the document and its review to the user. Send `approve_document` only with the user's explicit decision, and record their words in `notes`. Never approve on the user's behalf.
4. An approved document goes stale when a requirement it covers changes or its file is edited. Revise it and take it through review and approval again.

Briefs list the design documents that cover their requirements. Treat approved documents as binding.

## Keeping process proportional

The project's ceremony follows its phase (light, standard or strict); override it with `set_project` and `"ceremony"`, or `"phase"` to follow the phase again. Outside strict ceremony:

- An owner accepts its own `could` and `should` requirements. `must` requirements still need a manager.
- A design document that covers no must-have requirement is approved by team review alone and marked `auto_approved`. Only documents touching a must-have requirement, or every document in strict ceremony, reach the product owner.
- In light ceremony, a lesson whose source is a document the product owner sent back is accepted on proposal.

Let the tool do the bookkeeping: `submit_work` links the files named in its evidence, accepting a work item reviews its draft design documents, and capture gaps carry a draft lesson. Use `digest` to show the product owner what was decided without them. When a `process.overhead` or `process.prune` gap appears, lighten the process rather than adding steps.

## Lessons and portable teams

Roles get better through lessons. When work or a document is sent back, or a requirement fails verification, a `lesson.capture` gap asks the owning role to distil what to do differently.

1. `propose_lesson` with `by` and a `lesson`: `id`; `guidance`, one imperative sentence; `why`; `kind` (`do`, `avoid` or `check`); optional `role` and `method` it applies to; `portable` when it is craft knowledge worth taking to another project; and `source`, such as `document:world-sound`. Waive the capture gap instead when there is nothing to learn.
2. The role with authority over the lesson's role rules on it with `decide_lesson`. The proposer cannot rule on its own lesson. `retire_lesson` removes one that stopped being true.
3. Agents never read the lesson log directly. Each role distils its accepted lessons into a playbook per method with `write_playbook`: `by`, `role`, optional `method`, at most 8 short `lines`, and the `lessons` it covers. Briefs carry only the playbook for the role and the brief's method, falling back to at most six guidance sentences when no playbook exists. A `playbook.missing` or `playbook.stale` gap says when to write or refresh one. Outside strict ceremony a role's own playbook takes effect at once; otherwise its manager rules with `decide_playbook`.
4. `export_team` with `name` and `path` writes a team package: roles, review questions, goal kinds, recipes and portable lessons, with no project canon, requirements or designs. `create_team` with `package` set to that file starts a new project with the team and its lessons already in place.

## Agent files

`export_agents` writes `.claude/agents/ROLE.md` and `.codex/agents/ROLE.toml` from each role, the pillars and its owned requirements. It also maintains a marked section in the project's `CLAUDE.md` and `AGENTS.md` explaining how work runs through atk-agents, so any agent opening the project follows the process. Text outside the markers is never changed, and a hand-edited section is not replaced without `"overwrite":true`. Put Claude frontmatter settings such as `tools` or `model` in the role's `claude` object and Codex settings such as `model` or `model_reasoning_effort` in its `codex` object. Export refuses to replace files edited outside the tool. Move those edits into the role, or pass `"overwrite":true` when the user agrees. Use `render_agent` to preview one file.

Run `atk-agents --project DIR --session ID` to open the viewer. It shows the pillars, the trace from pillars to requirements to owners, the org chart, work and decisions, and the guide of open gaps.

```json
{"command":"propose_requirements","by":"audio-director","requirements":[{"id":"bell-strike","statement":"Each bell strike is audible over the ambience.","owner":"audio-director","pillar":"one-bell","priority":"must","topics":["audio-direction"],"acceptance":[{"text":"Strike peaks at least 9 dB above the ambience bed","method":"measure"}]}]}
```
