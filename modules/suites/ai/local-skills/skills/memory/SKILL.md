---
name: memory
description: Read and manually update durable plain-markdown agent memory across project (<repo>/memory/) and global (~/.local/share/agent-memory/) scopes using single-shot INDEX.md maps. Use when recalling durable decisions, preferences, or machine facts, or when the user explicitly asks to remember or save something to memory. Do not use for ephemeral session handoffs (use the handoff skill instead).
---

Manage durable, cross-model, cross-harness plain-markdown memory.

## Locations & Lifetimes

Keep durable memory strictly separate from ephemeral session handoffs:

- **Project memory:** `<repo>/memory/` (tracked in the repo; one uniform path across repos).
- **Global memory:** `~/.local/share/agent-memory/` (user-wide preferences, per-host hardware profiles, cross-project notes).
- **Ephemeral session state (NOT memory):** `.state/handoffs/` (or `~/.local/state/agent-handoffs/` outside git) — owned by the `handoff` skill (including rolling consolidation). Never write session handoffs, transient TODOs, or in-progress debug scratchpads into `memory/`.

## Reading (Automatic When Relevant)

1. Before non-trivial tasks, read `INDEX.md` in one shot:
   - `<repo>/memory/INDEX.md` first (if present in the current repo).
   - `~/.local/share/agent-memory/INDEX.md` when the task involves cross-project workflows, host/hardware/OS specifics, or user preferences.
   - Skip on trivial or self-contained replies.
2. Open **only** the 1–2 note files that match the task. Do **not** dump the entire memory directory into context.
3. **Optional search CLI (`mem`):** If `mem` is on `$PATH`, you can run `mem search <query>` (searches both project and global memory with FTS5 stemming + trigram typo matching, returning `[scope] path:line` snippets) or `mem list [all|project|global]` to inspect exact paths without guessing.
4. **Live state wins:** Memory records past decisions and facts. If live repo files or system state disagree with a note, trust live state and flag the stale note.

## Writing (Explicit / Manual Only)

1. **Never auto-write silently.** Create or edit memory **only** when the user explicitly asks (`remember`, `save to memory`, `update memory`) or confirms a proposed update after a verified milestone or fix.
2. **Update over duplicate:** Check `INDEX.md` first and update an existing note instead of creating overlapping files.
3. **Keep `INDEX.md` in sync:** Whenever you add, rename, or materially change a note, update its single line in `INDEX.md` in the same turn.
4. **No auto-commit:** Edit the markdown files only—do **not** run `git commit` or `git push` unless the user explicitly asks to commit.
5. **No secrets or PII:** Never record tokens, API keys, passwords, SOPS secrets, private SSH aliases, or private infrastructure internals.
6. **Ground in evidence:** Record only verified facts, decisions, or procedures. Reference source files/commits instead of pasting large logs or diffs.

## `INDEX.md` Format

Keep `INDEX.md` short (~30–80 lines), scannable, with **exact relative paths** and trailing synonym/typo keywords in backticks:

```markdown
# Memory Index (<project-name | global>)

> Read this file first. Open only the 1–2 files relevant to the current task.

## <Section>
- [Short Title](relative/path.md) — One-line summary of what fact/decision lives here. `tag1, synonym, flag`
```

## Note Format

Keep notes concise, focused on one concept per file, and readable without any custom parser:

```markdown
# <Short Title>

- **Updated:** YYYY-MM-DD
- **Scope:** project | global
- **Tags:** keyword1, keyword2, exact-flag

<Concise verified facts, decisions, rationale, or procedure.>
```
