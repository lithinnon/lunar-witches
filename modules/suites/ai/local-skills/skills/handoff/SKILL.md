---
name: handoff
description: Compact the current session into a concise, local-only handoff markdown file so a fresh agent (any model or harness) can continue without rereading the chat. Use when pausing work, switching sessions, or approaching context limits.
---

Write or update a concise handoff document so a fresh agent can immediately act without rereading this conversation.

## Where to save

- Inside a git repo: `.state/handoffs/YYYY-MM-DD-HHMM-<id>-<slug>.md` (keep `.state/` untracked/local-only; never commit handoff files by default).
- Outside a git repo: `${XDG_STATE_HOME:-~/.local/state}/agent-handoffs/YYYY-MM-DD-HHMM-<id>-<slug>.md` (create the directory if missing; `%LOCALAPPDATA%\agent-handoffs\` on Windows).
- If the user passed a focus or target path, honor it.

## ID & Updates (No Duplicates)

1. **Check existing handoffs first:** List `.state/handoffs/` (inside git) or grep `^- \*\*CWD:\*\* <cwd>$` in `${XDG_STATE_HOME:-~/.local/state}/agent-handoffs/` (outside git).
2. **Update existing `<id>` (default):** If a handoff exists for this workspace on the same branch/worktree, update it—even if this session did not run `resume <id>`:
   - **Read it in full first** (if not already read this session) so still-open items are never lost.
   - Merge carried-over open items with new progress, reuse its `<id>`, write `YYYY-MM-DD-HHMM-<id>-<slug>.md`, then **delete the previous file by exact path** (never wildcard-rm after writing).
3. **New `<id>` (exceptions only):** Pick a fresh 4-char lowercase hex `<id>` (e.g. `a7f3`) only when:
   - no handoff exists for this workspace,
   - the user asks for a new/separate handoff, or
   - work is on a separate branch, worktree, or isolated parallel track.
4. Always record **CWD** as the exact absolute working directory.

## Resuming

- **Turn-1 auto-check (when using tools; skip pure chat):**
  1. Check only this workspace (`.state/handoffs/` inside git; grep `^- \*\*CWD:\*\* <cwd>$` in `${XDG_STATE_HOME:-~/.local/state}/agent-handoffs/` outside git). Never read other projects' handoffs.
  2. Read the **newest** matching handoff in full before judging relevance (never skip from filename alone; open older ones only if relevant).
  3. Apply relevant context/constraints; ignore if unrelated. Never execute its `Next Steps` unless relevant to the request or explicitly resuming.
- **`resume <id>`:** Glob `*-<id>-*.md` in `.state/handoffs/` and `${XDG_STATE_HOME:-~/.local/state}/agent-handoffs/`.
- **`read handoff` / `resume handoff` (no ID):** Read the newest matching handoff for this workspace and continue in the same turn. If multiple match, note the picked `<id>` + other IDs (with `ls -1t`) in one line; do not stall.

## Rules

- **Dense rolling budget (`<= 65 lines`, `~5 KB` max):** Use terse `key: value` / 1–2 line bullets, not narrative prose. On rolling updates, **prune** resolved `Done`, `Verification`, and `Blocked` items that no longer affect `Next Steps` (keep at most a 1-line pointer for shipped commits).
- **No `AGENTS.md` duplication:** Record only session/task-specific `Constraints`, not rules already in `AGENTS.md`.
- Include the current timestamp and state that claims reflect that moment—the next agent must re-verify live state (git status, branch, files) before acting.
- **Ground every claim in evidence.** Never write unverified assumptions into Done; mark unknowns `UNKNOWN`.
- **Reference, don't copy.** Link plans, specs, ADRs, issues, commits, or file paths instead of pasting diffs or long logs.
- **Redact secrets.** Never include API keys, passwords, tokens, private endpoints, or PII.
- Write `None` for empty sections rather than inventing filler.

## Format

```markdown
# Handoff: <Short Task Title>

- **ID:** <4hex>
- **CWD:** <absolute working directory>
- **Timestamp:** YYYY-MM-DD HH:MM TZ
- **Note:** State captured at this moment. Re-verify git status, files, and running checks before acting.

## Goal
<1–2 lines: objective and scope boundaries.>

## Constraints
- <Active user rules, preferences, or prohibitions that still apply.>

## Progress
- **Done:** <Completed items with concrete evidence/paths/commits.>
- **In Progress:** <Unfinished work; or None.>
- **Blocked / Didn't Work:** <Dead ends, rejected approaches + why, or blockers; or None.>

## Verification
- `<exact command>` — <PASS / FAIL / NOT RUN + key signal>

## Context
- <Only the key file paths, git branch/commit, uncommitted changes, or exact errors needed to continue.>

## Next Steps
1. <The single concrete action the next agent can run immediately.>
2. <Follow-up step(s), if known.>
```

## Finish

1. Re-read the written file once to confirm: `<= 65 lines / ~5 KB`, any superseded file was deleted by exact path, and a fresh agent can start at **Next Steps #1** without asking clarifying questions.
2. Reply with the exact saved file path and its `ID`.
