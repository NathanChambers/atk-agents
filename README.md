# atk-agents

Set up a project team with an AI agent: vision, pillars, roles, traceable requirements, delegated work and independent verification. Review the whole system in a local browser viewer.

**Status:** Experimental. The command API, rules and team document format may change.

## What you can do

- Capture a project's concept and pillars, and build a team with a clear chain of authority.
- Grow requirements that trace to pillars, carry checkable acceptance criteria, and record who proposed and accepted them.
- Assign work with generated briefs, review submissions, and verify requirements with evidence from a role that did not do the work.
- Export each role as a Claude Code subagent (`.claude/agents/*.md`) and a Codex custom agent (`.codex/agents/*.toml`).

## Install

Install a stable Rust toolchain. From the atk-agents source checkout, run:

```sh
cargo install --path . --locked
```

Cargo installs `atk-agents-cli` for your agent and `atk-agents` for the browser viewer.

## Use with an agent

Add the [`atk-agents` skill](.agents/skills/atk-agents/SKILL.md) using your agent's skill installation instructions. Open the agent in your project directory and give it a task.

> Set up a team for my game idea: a melancholy bell-ringer explores a drowned town at night.

For a fresh team, give the agent the project purpose and the first outcome you want. The agent can use that brief to create the team, propose roles and requirements, and assign the first task.

Run `export_agents` in the intended team session to write its project instructions into `AGENTS.md` and `CLAUDE.md`. Refresh those files with the same command after upgrading atk-agents. A fresh agent conversation opened in that project can use the named session to resume matching work or assign a new item. Keep disposable validation projects under the OS temporary directory.

## Open the viewer

Run `atk-agents` from your project directory. Open the printed URL in your browser. Pass `--session ID` to select a specific team at startup. To share the read-only viewer on your local network, run `atk-agents --lan --port 7890` and open `http://<host LAN IP>:7890` on the other device. The viewer follows saved changes and shows:

- **Overview** puts your review queue and active work first. **Project** holds the project description, progress, and the pillar-by-role coverage matrix.
- **Review** shows pending decisions and decision history. Open a pending review to see the decision summary before the document.
- **Pillars** shows which requirements trace to each pillar. **Team** lists roles and reporting lines, with playbooks and lessons in a separate view.
- **Requirements**: a searchable, filterable list grouped by pillar, owner or status, with a detail pane showing acceptance criteria, ownership, traces, design documents, work, verification and open gaps.
- **Documents** has a searchable list and an optional thumbnail gallery, both ordered by most recently added. The reader renders Markdown with tables, images, and links to related work and requirements.
- **Work** separates goals from assignments. Open a goal to reach its deliverables and linked outputs. **Team checks** lists follow-ups by role. Routine checks are hidden by default.

Every requirement, role, pillar and document links to the others, and each page has its own address, such as `#/requirement/eva`. Press `/` to search.

In the local viewer, open **Snapshots** and select **Capture** to save the current page, selected record, and filters. A blank name uses a short default such as **Snapshot 1**. The list can restore, delete, or copy a reference to each snapshot. Paste the copied reference into your agent conversation. The agent can call `viewer_snapshot` with that ID or `list_viewer_snapshots` to find saved views. To ask about the open viewer without creating a snapshot, use `list_viewer_sessions` and `viewer_context`. Pass an ID to `viewer_context` when multiple tabs are active. These commands are available through the CLI and MCP, and capture operations leave the saved team revision unchanged.

## How it guides the agent

Every editing reply includes `gaps`, focused on the role that acted; read-only replies carry only counts. The gaps are what the team is missing or has not verified, ordered blocking first. A gap names the rule it comes from, the role expected to act, what to do (derive, refine, decide, verify and so on), the command to send, and the context needed. The tool checks structure and authority. The agent writes the content, so requirements keep growing as work reveals new needs.

The rules come from common project practice, such as single accountable owners (RACI), verifiable requirements (ISO/IEC/IEEE 29148), independent verification, team-size limits and stage-gated phases. Send `{"command":"rules"}` to read them with their sources. The first template, `game`, describes a small game development team with concept, pre-production, production and release phases. Treat both as a starting point to refine through use.

## Commands

Send JSON to `atk-agents-cli --project DIR --session ID` through stdin, `--command JSON` or `--file FILE`. Use `--mcp` for stdio MCP and `--commands` for the machine-readable catalog.

### Resume a known goal

Follow the project’s preflight instructions. With the goal ID in hand, send one compact batch to the named team session:

```json
{"commands":[{"command":"inspect","goal":"release"},{"command":"goal_readiness","goal":"release"}],"compact":true}
```

Use `runnable`, `blocked_work`, and `pending_reviews` to choose the next action. Once you identify matching runnable work, request its execution brief with `{"command":"brief","work":"smoke-test","format":"execution"}`. The brief includes accepted predecessor evidence. The execution response also returns `work` and `agent`, with the assigned role ID and project-relative `codex` and `claude` export paths. Select the exported agent by role in the host and pass it the `brief` string. If you need to discover the goal or check team-wide gaps, start with `status` and narrow `inspect` as you find IDs.

### Batch commands

Batch known steps in a JSON array or use the object form below. The MCP `batch` tool takes the same object. Later commands see earlier changes in the batch. The team document saves after every command succeeds. Export commands can also write external files.

```json
{"commands":[{"command":"assign_work","id":"smoke-test","role":"verification-lead","goal":"release","task":"Run the release smoke test."},{"command":"goal_readiness","goal":"release"}],"compact":true,"dry_run":true}
```

- `compact: true` works on individual commands and on batch envelopes. Compact assignment replies include a `brief_request` for the execution brief. Compact automatic gaps keep their counts, targets, actors and next commands.
- `dry_run: true` on a batch simulates the commands in order and returns their results with `document_saved: false`. It does not save the document or write exports. Reads of external files see the current disk contents.
- A failed batch command reports the one-based `failed_command`, the command name when available, and `document_saved: false`.

Use `--debug` in CLI or MCP mode to write a JSONL trace under `.team/recordings/ID/`. It captures native requests, replies and the observed session revision before and after each request. Revisions are `null` when the request fails before loading the session or when no document exists. Run `atk-agents-cli --replay FILE` to read a trace as JSONL. Replay reads the record without running the commands.

### Background editor jobs

Send `batch_submit` through the CLI or MCP with a stable `id` and a `commands` array when a job needs to outlive its client connection. Repeat the same ID and commands if you lose the acknowledgement. Poll `batch_status` with that ID and add `"reply":1` to retrieve the first saved command reply.

The background job stops at the first failure and retains earlier successful commands. To save several team edits together, submit a single native `batch` command inside the job.

Use `editor_lease` with the action `status`, `renew`, `pin`, `unpin`, or `close_when_idle` to control the session's editor lifetime.

### Version-bound evidence

Add project-relative local files to a submission with `evidence_files`. The tool records their SHA-256 hashes. Existing `evidence` entries still carry notes, URLs, and other unversioned evidence, and you can provide either field or both.

```json
{"command":"submit_work","id":"sensor-outline","summary":"64 mm contour exported.","evidence_files":["design/sensor-contour.json"]}
```

Changing or removing a version-bound file prevents work acceptance and blocks dependent work in `goal_readiness`, `schedule`, and its execution brief. Goal closure checks the same files. A dependent submission remembers the accepted versions it used, including version-bound files passed through intermediate work.

Restore the original bytes to recover the accepted handoff. To replace them intentionally while the goal is open, an eligible reviewer can request a new review:

```json
{"command":"refresh_work_evidence","id":"sensor-outline","by":"tooling-lead","note":"Recheck the revised 68 mm contour."}
```

The work goes back to Submitted and keeps the previous fingerprint and review record. Review the replacement with `review_work`. After its acceptance, refresh and review accepted downstream work that needs to adopt the replacement. For a downstream submission still in review, reject it and submit it again against the current handoff. Historical closed goals keep their recorded reviews.

| Command | Purpose |
| --- | --- |
| `create_team` | Start a team with `name` and optional `summary`. The agent asks what the team does and proposes roles for you to confirm. |
| `set_project` | Change `name`, `summary`, `phase` or `ceremony` (`light`, `standard`, `strict`, or `phase` to follow the phase default). Lighter ceremony lets owners accept could and should requirements and approves designs without must-have coverage by team review alone. |
| `set_pillar`, `remove_pillar` | Add, replace or remove a pillar by `id`. |
| `set_role`, `remove_role` | Add or replace a complete `role`, or remove an unreferenced one. |
| `propose_requirements` | Propose requirements `by` a role. Each has `id`, `statement`, `owner`, and optional `pillar`, `parent`, `priority`, `topics`, `acceptance`, `depends_on`, `conflicts_with`, `rationale` and `origin`. |
| `update_requirement` | Apply `changes` to a requirement, acting `by` a role with authority over its owner. Changing a verified requirement's statement or acceptance resets it to accepted. |
| `decide_requirement` | Accept or reject a proposal. The proposer cannot rule on its own proposal. |
| `decide` | Record a decision that `resolves` conflicting requirements, optionally rejecting some. Only a role with authority over every owner can decide. |
| `create_goal`, `close_goal` | Start a goal of a template kind, such as `world-concept` or `character-concept`, or `custom`, and close it when every deliverable is accepted. Its gaps list each deliverable with its responsible role and method. |
| `delete_goal`, `delete_work` | Delete a goal and all of its tasks or delete a single task. Supply the record `id` and acting role `by`. |
| `assign_work` | Assign a task to a role, optionally for a goal's `deliverable`, with extra `depends_on` work, and return its brief. Deliverables can only go to their owner or contributors. Dependency cycles are refused. |
| `claim_work` | Claim a runnable assignment by `id` and `worker`, a run-specific ID. Returns the execution brief. Retry with the same worker to recover the existing claim. |
| `release_work` | Release a claim by `id` and its current `worker`. A role with authority over the assigned role can recover the claim with `by` and `reason`. |
| `schedule` | Group open work into waves using deliverable and work dependencies. Use `runnable` for work that can start now and `pending_reviews` for submitted work. |
| `goal_readiness` | Read one `goal` for runnable work IDs, pending reviewers, unavailable reviewers on open assignments, unsettled dependencies and the structured reasons `close_goal` would refuse closure. |
| `checkpoint_work` | Replace the latest checkpoint on an open assignment with `progress`, `next_action`, and optional `blocker` or `context`. Pass the current `worker` for claimed work. The execution brief shows it when work resumes. Keep using `log_work` for chronological notes. |
| `submit_work`, `review_work` | Submit work with evidence, then accept it or send it back. The maker cannot review it. |
| `verify` | Record a pass or fail with evidence. Roles that delivered the work cannot verify it. |
| `link_document`, `unlink_document` | Register a document by `id` with its `owner`, `kind` (file, url, or an ATK tool session), `location` and the requirements it `covers`. Its `purpose` is `design` by default, which needs review and approval; `canon` for binding facts that every brief includes; or `reference` for inspiration and supporting material. Changing the location, coverage or purpose returns it to draft. |
| `review_document` | A role other than the owner accepts or rejects a document. |
| `approve_document` | The product owner, the user, accepts or sends back a reviewed document. Approval records the covered requirements and file content, so later changes mark it stale. |
| `propose_lesson`, `decide_lesson`, `retire_lesson` | Capture what a role should do differently after a send-back or failed check, have a role with authority accept it, and retire it when it stops being true. Accepted lessons go into matching briefs and agent files. |
| `digest` | Summarise what was decided without the product owner: designs approved by team review, requirements accepted by their owners and lessons accepted automatically, with process steps against outputs for a goal. |
| `write_playbook`, `decide_playbook` | Distil a role's lessons for a method into at most 8 short lines. Briefs carry playbooks instead of the full lessons, which stay in the log with their reasons. |
| `export_team` | Write a portable team package with roles, review questions, goal kinds, recipes and portable lessons. Start a new project from it with `create_team` and `package`. |
| `waive`, `unwaive` | Record or remove a reasoned exception for one gap. |
| `export_agents` | Write agent files for every role, remove files for deleted roles, and maintain the marked atk-agents section in the project's `CLAUDE.md` and `AGENTS.md`. Files or sections edited outside the tool are not replaced without `"overwrite":true`. |
| `status`, `inspect`, `brief`, `render_agent`, `rules`, `help` | Read gaps; the whole team, or one `requirement`, `work` item, `document`, `role` or `goal` with its related items; a brief (by `role`, or by `work` item); one agent file; the rules, goal kinds and method recipes; or help, where a command name as `topic` returns its fields and an example. |

Teams are saved under `.team/sessions/ID/document.json`.

Use `{"command":"brief","work":"ID","format":"execution"}` for a concise brief for an existing assignment. The MCP `brief` tool accepts the same `work` and `format` arguments. Execution briefs include the role's guidance, requirements, canon and handoffs. Use `help` with the name of a workflow command as `topic` for its fields and an example. Omit `format` to get the full brief with workflow examples.

When several workers choose from the same queue, claim an item before starting. Active claims appear in `claimed_work` in schedule and readiness. Use that worker ID on `log_work` and `submit_work` until submission clears the claim. Unclaimed work still accepts those commands without a worker. For recovery, use the worker ID shown on the current claim so an old release cannot clear another worker's assignment.

### Delete goals or tasks

Use `delete_goal` as the goal lead or its manager. The reply lists the removed task IDs in `deleted_work`, including any claimed tasks. Use `delete_work` as the task owner or its manager to remove one task. Deletion clears dependencies and evidence references to the deleted tasks, detaches linked document entries, and keeps project files. If the latest requirement verification cites a deleted task, the requirement returns to accepted for fresh verification.

Send a single command or use the existing batch on either CLI or MCP. A failed batch leaves the session unchanged. Set `dry_run` to preview the cascade.

```json
{"commands":[
  {"command":"delete_goal","id":"exploration","by":"lead"},
  {"command":"delete_work","id":"standalone-draft","by":"lead"}
],"dry_run":true}
```

Use `{"command":"goal_readiness","goal":"ID"}` after planning work and before scheduling, reviewing or closing it. The query prefers the worker's closest manager for review, then looks for a role with authority over a requirement attached to that work. If `review_blockers` or `pending_reviews` reports `no_independent_reviewer`, check that the assignment covers the applicable accepted requirements. A work item owned by the root role can be reviewed by another role with authority over one of those requirements.

## License

[MIT](LICENSE)
