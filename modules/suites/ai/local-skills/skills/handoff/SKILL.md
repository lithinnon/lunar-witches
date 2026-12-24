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

- **New handoff:** Pick a unique 4-char lowercase hex `<id>` (e.g. `a7f3`) not already used in the target handoffs directory.
- **Continuing / updating a handoff:** If this session already wrote a handoff or resumed from an existing one, **reuse its `<id>`**, write the updated file with the new timestamp (`YYYY-MM-DD-HHMM-<id>-<slug>.md`), and **delete the superseded `*-<id>-*.md` file** so strictly one file exists per `<id>`.
- Record **CWD** in the header as the exact absolute working directory so a fresh session can grep for it without knowing the ID.

## Resuming

- **Automatic turn-1 check (when using tools):** On turn 1 of any conversation that uses tools (skip only pure chat replies needing no tools), check only handoffs scoped to the current workspace (`.state/handoffs/` inside git; grep `^- \*\*CWD:\*\* <current cwd>$` in `${XDG_STATE_HOME:-~/.local/state}/agent-handoffs/` outside git — never pull in handoffs from other projects). Always read the **newest** matching handoff in full before judging relevance (never skip based on filename alone; open older ones only if relevant). Apply relevant context/constraints, ignore it if unrelated, and do **not** execute its `Next Steps` unless relevant to the request or explicitly asked to resume.
- If the user gives an ID (e.g. `resume a7f3`): glob `*-a7f3-*.md` in `.state/handoffs/` (if in a git repo) and `${XDG_STATE_HOME:-~/.local/state}/agent-handoffs/`.
- If the user says `read handoff` / `resume handoff` with no ID:
  - Inside a git repo: check `.state/handoffs/`.
  - Outside a git repo: grep `^- \*\*CWD:\*\* <current cwd>$` in `${XDG_STATE_HOME:-~/.local/state}/agent-handoffs/`.
  - Always read the **newest** matching handoff and continue immediately in the same turn. If multiple matches exist, note in one line that you picked the latest (`<id>`), list the other matching IDs (plus a quick `ls -1t` command to list handoffs), and do **not** stall waiting for confirmation.

## Rules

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
<What we are trying to achieve and scope boundaries.>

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

1. Re-read the written file once to confirm a fresh agent could start at **Next Steps #1** without asking clarifying questions.
2. Reply with the exact saved file path and its `ID`.
