---
name: handoff
description: Compact the current session into a concise, local-only handoff markdown file so a fresh agent (any model or harness) can continue without rereading the chat. Use when pausing work, switching sessions, or approaching context limits.
---

Write a concise handoff document so a fresh agent can immediately act without rereading this conversation.

## Where to save

- Inside a git repo: `.state/handoffs/YYYY-MM-DD-HHMM-<slug>.md` (keep `.state/` untracked/local-only; never commit handoff files by default).
- Outside a git repo: `${XDG_STATE_HOME:-~/.local/state}/agent-handoffs/YYYY-MM-DD-HHMM-<slug>.md` (create the directory if missing; `%LOCALAPPDATA%\agent-handoffs\` on Windows).
- If the user passed a focus or target path, honor it.

## Rules

- Include the current timestamp and state that claims reflect that moment—the next agent must re-verify live state (git status, branch, files) before acting.
- **Ground every claim in evidence.** Never write unverified assumptions into Done; mark unknowns `UNKNOWN`.
- **Reference, don't copy.** Link plans, specs, ADRs, issues, commits, or file paths instead of pasting diffs or long logs.
- **Redact secrets.** Never include API keys, passwords, tokens, private endpoints, or PII.
- Write `None` for empty sections rather than inventing filler.

## Format

```markdown
# Handoff: <Short Task Title>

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
2. Reply with the exact saved file path.
