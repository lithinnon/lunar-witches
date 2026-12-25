---
name: memory
description: Read, auto-update (4-gate test), and prune plain-markdown memory across <repo>/memory/ and ~/.local/share/agent-memory/ via INDEX.md and `mem`. Use for durable decisions, preferences, or host/tool quirks. Not for ephemeral session handoffs (use `handoff`).
---

Manage durable plain-markdown memory across project and global scopes.

## Scopes & Boundaries

- **Project (`<repo>/memory/`):** repo-specific decisions, gotchas, standing verification dates (git-tracked).
- **Global (`~/.local/share/agent-memory/`):** cross-project preferences, host hardware profiles (`hardware/<host>.md`), cross-repo notes.
- **Not memory:** ephemeral session state/TODOs belong in `.state/handoffs/` or `~/.local/state/agent-handoffs/` (`handoff` skill).

## Reading

1. On Turn 1 (skip pure chat), read `<repo>/memory/INDEX.md` (if present) and `~/.local/share/agent-memory/INDEX.md` (when host/prefs/cross-repo context applies) in one batch.
2. Open **only** the 1–2 matching notes; never dump whole directories.
3. **Optional CLI (`mem`):** `mem search <query>` (FTS5 porter + trigram across both scopes) or `mem list [all|project|global]`.
4. **Live state wins:** If repo/system state contradicts a note, trust live state and immediately prune/update the stale note.

## Writing (Bounded Auto-Write + Loud Report)

1. **4-Gate Test (ALL 4 required to auto-write):**
   - **Verified:** proven by command output, live test, or user correction (never guesses).
   - **Durable:** still useful weeks/months later (next-session state -> `handoff`).
   - **Non-greppable:** preferences, *why*, hardware/driver/tool quirks, dead ends, standing dates.
   - **High regret:** forgetting repeats a real mistake or breaks a user rule.
   - **Write:** user corrections, proven non-obvious quirks, host hardware changes, standing date windows. Always obey explicit `remember`/`prune` requests.
   - **Skip:** routine feature/fix commits, code mirrors, mid-task TODOs, unverified hypotheses, secrets.
2. **Route scope strictly:** Repo facts -> `<repo>/memory/`; personal/host/cross-repo facts -> `~/.local/share/agent-memory/`. Never put personal/private facts into public `<repo>/memory/`.
3. **Prune stale lines:** Delete/update resolved or contradicted entries immediately.
4. **Update over duplicate:** Edit existing notes first; keep `INDEX.md` in sync (`<= 60` lines) in the same turn.
5. **Loud report (never silent):** End your reply with 1 line: `Memory updated: <path> (+added / -pruned)`.
6. **Token-efficient & cross-model:** Terse bullets, concrete paths/flags/bounds (frontier- and local-LLM friendly); link files/commits instead of pasting logs/diffs.
7. **Safety:** Never `git commit`/`push` any memory repo unless asked. Never store keys, tokens, passwords, SOPS secrets, or private infra internals.

## Formats

**`INDEX.md`** (`<= 60` lines, exact relative paths, trailing backtick tags):
```markdown
# Memory Index (<project | global>)

## <Section>
- [Title](rel/path.md) — One-line summary. `tag1, synonym`
```

**Note** (one concept per file, plain markdown):
```markdown
# <Title>

- **Updated:** YYYY-MM-DD
- **Scope:** project | global
- **Tags:** tag1, tag2

<Terse verified facts, rationale, or bounds.>
```
