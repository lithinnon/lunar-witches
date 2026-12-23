#!/usr/bin/env python3
"""mem — Tier 1 disposable SQLite FTS5 (porter + trigram) search CLI for agent memory."""

from __future__ import annotations

import argparse
import contextlib
import fcntl
import json
import os
import re
import sqlite3
import sys
from pathlib import Path
from typing import Any, Iterator

SCHEMA_VERSION = 1
TOKEN_RE = re.compile(r"[A-Za-z0-9_]+")
INDEX_LINK_RE = re.compile(r"^\s*-\s*\[([^\]]+)\]\(([^)]+)\)\s*(?:—|--|-)?\s*(.*)$")


def default_global_root() -> Path:
    env = os.environ.get("AGENT_MEMORY_GLOBAL")
    if env:
        return Path(env).expanduser().resolve()
    return (Path.home() / ".local" / "share" / "agent-memory").resolve()


def default_cache_path() -> Path:
    env = os.environ.get("AGENT_MEMORY_CACHE")
    if env:
        return Path(env).expanduser().resolve()
    xdg = os.environ.get("XDG_CACHE_HOME")
    base = Path(xdg).expanduser() if xdg else (Path.home() / ".cache")
    return (base / "agent-memory" / "index.db").resolve()


def detect_project_root(explicit: str | None = None) -> Path | None:
    if explicit:
        p = Path(explicit).expanduser().resolve()
        mem = p if p.name == "memory" else (p / "memory")
        return mem if mem.is_dir() else None

    cur = Path.cwd().resolve()
    for parent in (cur, *cur.parents):
        if (parent / ".git").exists():
            mem = parent / "memory"
            return mem if mem.is_dir() else None
    mem = cur / "memory"
    return mem if mem.is_dir() else None


def iter_markdown_files(root: Path, include_index: bool = False) -> list[Path]:
    if not root.is_dir():
        return []
    out: list[Path] = []
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = sorted(d for d in dirnames if d != ".git" and not d.startswith("."))
        for fn in sorted(filenames):
            if not fn.endswith(".md"):
                continue
            p = Path(dirpath) / fn
            rel = p.relative_to(root).as_posix()
            if not include_index and rel == "INDEX.md":
                continue
            out.append(p)
    return out


def _remove_db_files(path: Path) -> None:
    for suffix in ("", "-wal", "-shm"):
        p = Path(str(path) + suffix)
        try:
            p.unlink()
        except FileNotFoundError:
            pass


@contextlib.contextmanager
def cache_lock(cache_path: Path) -> Iterator[None]:
    cache_path.parent.mkdir(parents=True, exist_ok=True)
    lock_path = Path(str(cache_path) + ".lock")
    with lock_path.open("a+") as lf:
        fcntl.flock(lf.fileno(), fcntl.LOCK_EX)
        try:
            yield
        finally:
            fcntl.flock(lf.fileno(), fcntl.LOCK_UN)


def open_db(cache_path: Path, force_rebuild: bool = False) -> sqlite3.Connection:
    cache_path.parent.mkdir(parents=True, exist_ok=True)
    if force_rebuild:
        _remove_db_files(cache_path)

    def _init(path: Path) -> sqlite3.Connection:
        con = sqlite3.connect(str(path), timeout=10.0)
        con.row_factory = sqlite3.Row
        ver = con.execute("PRAGMA user_version").fetchone()[0]
        if ver != SCHEMA_VERSION:
            con.close()
            _remove_db_files(path)
            con = sqlite3.connect(str(path), timeout=10.0)
            con.row_factory = sqlite3.Row
            con.executescript(
                f"""
                PRAGMA journal_mode=WAL;
                PRAGMA synchronous=NORMAL;
                CREATE TABLE files (
                    path TEXT PRIMARY KEY,
                    root TEXT NOT NULL,
                    relpath TEXT NOT NULL,
                    mtime_ns INTEGER NOT NULL,
                    size INTEGER NOT NULL,
                    content TEXT NOT NULL
                );
                CREATE INDEX idx_files_root ON files(root);
                CREATE VIRTUAL TABLE fts_porter USING fts5(
                    path UNINDEXED,
                    relpath,
                    content,
                    tokenize='porter unicode61'
                );
                CREATE VIRTUAL TABLE fts_trigram USING fts5(
                    path UNINDEXED,
                    relpath,
                    content,
                    tokenize='trigram'
                );
                PRAGMA user_version = {SCHEMA_VERSION};
                """
            )
        return con

    try:
        return _init(cache_path)
    except sqlite3.DatabaseError:
        _remove_db_files(cache_path)
        return _init(cache_path)


def sync_root(con: sqlite3.Connection, root: Path) -> None:
    root_str = str(root)
    existing = {
        row["path"]: (row["mtime_ns"], row["size"])
        for row in con.execute(
            "SELECT path, mtime_ns, size FROM files WHERE root = ?", (root_str,)
        )
    }

    live_files = iter_markdown_files(root, include_index=False)
    seen: set[str] = set()
    dirty = False

    for p in live_files:
        p_str = str(p)
        seen.add(p_str)
        try:
            st = p.stat()
        except OSError:
            continue
        sig = (st.st_mtime_ns, st.st_size)
        if existing.get(p_str) == sig:
            continue

        try:
            content = p.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue

        relpath = p.relative_to(root).as_posix()
        con.execute("DELETE FROM fts_porter WHERE path = ?", (p_str,))
        con.execute("DELETE FROM fts_trigram WHERE path = ?", (p_str,))
        con.execute(
            """
            INSERT INTO files(path, root, relpath, mtime_ns, size, content)
            VALUES (?, ?, ?, ?, ?, ?)
            ON CONFLICT(path) DO UPDATE SET
                root = excluded.root,
                relpath = excluded.relpath,
                mtime_ns = excluded.mtime_ns,
                size = excluded.size,
                content = excluded.content
            """,
            (p_str, root_str, relpath, st.st_mtime_ns, st.st_size, content),
        )
        con.execute(
            "INSERT INTO fts_porter(path, relpath, content) VALUES (?, ?, ?)",
            (p_str, relpath, content),
        )
        con.execute(
            "INSERT INTO fts_trigram(path, relpath, content) VALUES (?, ?, ?)",
            (p_str, relpath, content),
        )
        dirty = True

    stale = set(existing.keys()) - seen
    if stale:
        for p_str in stale:
            con.execute("DELETE FROM files WHERE path = ?", (p_str,))
            con.execute("DELETE FROM fts_porter WHERE path = ?", (p_str,))
            con.execute("DELETE FROM fts_trigram WHERE path = ?", (p_str,))
        dirty = True

    if dirty:
        con.commit()


def quote_fts(term: str) -> str:
    return '"' + term.replace('"', '""') + '"'


def token_trigrams(tok: str) -> list[str]:
    low = tok.lower()
    if len(low) < 3:
        return []
    return list(dict.fromkeys(low[i : i + 3] for i in range(len(low) - 2)))


def best_snippet(content: str, tokens: list[str], trigrams: list[str]) -> tuple[int, str]:
    lines = content.splitlines()
    if not lines:
        return 1, ""

    best_idx = 0
    best_score = -1.0
    low_tokens = [t.lower() for t in tokens if t]

    for idx, line in enumerate(lines):
        low = line.lower()
        score = 0.0
        for tok in low_tokens:
            if tok in low:
                score += 4.0
        for tg in trigrams:
            if tg in low:
                score += 1.0
        # Slight preference for non-header body lines on ties
        if score > 0 and not line.lstrip().startswith("#"):
            score += 0.1
        if score > best_score:
            best_score = score
            best_idx = idx

    # Build a compact 1–2 line snippet around best_idx
    snippet_lines = [lines[best_idx].strip()]
    if len(snippet_lines[0]) < 80 and best_idx + 1 < len(lines):
        nxt = lines[best_idx + 1].strip()
        if nxt and not nxt.startswith("#"):
            snippet_lines.append(nxt)
    snippet = " | ".join(s for s in snippet_lines if s)
    if len(snippet) > 220:
        snippet = snippet[:217] + "..."
    return best_idx + 1, snippet


def search_memory(
    con: sqlite3.Connection,
    roots: list[tuple[str, Path]],
    query: str,
    limit: int,
) -> list[dict[str, Any]]:
    tokens = TOKEN_RE.findall(query)
    if not tokens or not roots:
        return []

    root_scope = {str(r): scope for scope, r in roots}
    root_list = list(root_scope.keys())
    placeholders = ",".join("?" for _ in root_list)

    # Track best score + match kind per file path
    scored: dict[str, tuple[float, str]] = {}

    def record(path: str, score: float, kind: str) -> None:
        prev = scored.get(path)
        if prev is None or score > prev[0]:
            scored[path] = (score, kind)

    # 1) FTS5 Porter AND query (highest precision, handles stemming)
    and_expr = " AND ".join(quote_fts(t) for t in tokens)
    rows = con.execute(
        f"""
        SELECT f.path, bm25(fts_porter, 0.0, 2.0, 1.0) AS rank
        FROM fts_porter
        JOIN files f ON f.path = fts_porter.path
        WHERE f.root IN ({placeholders}) AND fts_porter MATCH ?
        ORDER BY rank
        LIMIT ?
        """,
        (*root_list, and_expr, max(limit * 3, 15)),
    ).fetchall()
    for row in rows:
        # bm25() in SQLite FTS5 is negative (more negative = better)
        record(row["path"], 100.0 - float(row["rank"]), "porter")

    # 2) FTS5 Porter OR query (multi-term partial matches)
    if len(tokens) > 1 and len(scored) < limit:
        or_expr = " OR ".join(quote_fts(t) for t in tokens)
        rows = con.execute(
            f"""
            SELECT f.path, bm25(fts_porter, 0.0, 2.0, 1.0) AS rank
            FROM fts_porter
            JOIN files f ON f.path = fts_porter.path
            WHERE f.root IN ({placeholders}) AND fts_porter MATCH ?
            ORDER BY rank
            LIMIT ?
            """,
            (*root_list, or_expr, max(limit * 3, 15)),
        ).fetchall()
        for row in rows:
            record(row["path"], 60.0 - float(row["rank"]), "porter-or")

    # 3) FTS5 Trigram typo / mangled-token search
    all_trigrams: list[str] = []
    per_token_trigrams: list[list[str]] = []
    for tok in tokens:
        tgs = token_trigrams(tok)
        if tgs:
            per_token_trigrams.append(tgs)
            all_trigrams.extend(tgs)
    all_trigrams = list(dict.fromkeys(all_trigrams))

    if all_trigrams and len(scored) < limit:
        tg_expr = " OR ".join(quote_fts(tg) for tg in all_trigrams)
        rows = con.execute(
            f"""
            SELECT f.path, f.relpath, f.content, bm25(fts_trigram, 0.0, 2.0, 1.0) AS rank
            FROM fts_trigram
            JOIN files f ON f.path = fts_trigram.path
            WHERE f.root IN ({placeholders}) AND fts_trigram MATCH ?
            ORDER BY rank
            LIMIT ?
            """,
            (*root_list, tg_expr, max(limit * 6, 30)),
        ).fetchall()

        for row in rows:
            hay = (row["relpath"] + "\n" + row["content"]).lower()
            # Compute best per-token trigram overlap ratio to reject 1-trigram noise
            ratios: list[float] = []
            for tgs in per_token_trigrams:
                hits = sum(1 for tg in tgs if tg in hay)
                ratios.append(hits / len(tgs))
            avg_ratio = sum(ratios) / len(ratios)
            max_ratio = max(ratios)
            min_needed = 0.45 if len(all_trigrams) >= 3 else 0.5
            if max_ratio < min_needed:
                continue
            score = 30.0 * avg_ratio + 20.0 * max_ratio - 0.1 * float(row["rank"])
            record(row["path"], score, "trigram")

    if not scored:
        return []

    ranked_paths = sorted(scored.items(), key=lambda kv: kv[1][0], reverse=True)[:limit]
    results: list[dict[str, Any]] = []
    for path_str, (score, kind) in ranked_paths:
        row = con.execute(
            "SELECT path, root, relpath, content FROM files WHERE path = ?", (path_str,)
        ).fetchone()
        if not row:
            continue
        line_no, snippet = best_snippet(row["content"], tokens, all_trigrams)
        results.append(
            {
                "scope": root_scope[row["root"]],
                "path": row["path"],
                "relpath": row["relpath"],
                "line": line_no,
                "match": kind,
                "score": round(score, 2),
                "snippet": snippet,
            }
        )
    return results


def parse_index_summaries(root: Path) -> dict[str, str]:
    idx = root / "INDEX.md"
    if not idx.is_file():
        return {}
    summaries: dict[str, str] = {}
    for line in idx.read_text(encoding="utf-8", errors="replace").splitlines():
        m = INDEX_LINK_RE.match(line)
        if m:
            _title, rel, rest = m.groups()
            summaries[rel.strip()] = rest.strip()
    return summaries


def cmd_list(roots: list[tuple[str, Path]], as_json: bool) -> int:
    entries: list[dict[str, str]] = []
    for scope, root in roots:
        summaries = parse_index_summaries(root)
        for p in iter_markdown_files(root, include_index=False):
            rel = p.relative_to(root).as_posix()
            entries.append(
                {
                    "scope": scope,
                    "path": str(p),
                    "relpath": rel,
                    "summary": summaries.get(rel, "(unindexed in INDEX.md)"),
                }
            )

    if as_json:
        print(json.dumps(entries, indent=2))
        return 0

    if not entries:
        print("No memory notes found.")
        return 0

    for e in entries:
        print(f"[{e['scope']}] {e['path']} — {e['summary']}")
    return 0


def active_roots(scope: str, project_override: str | None) -> list[tuple[str, Path]]:
    roots: list[tuple[str, Path]] = []
    if scope in ("all", "project"):
        proj = detect_project_root(project_override)
        if proj is not None:
            roots.append(("project", proj))
    if scope in ("all", "global"):
        glob = default_global_root()
        if glob.is_dir():
            roots.append(("global", glob))
    return roots


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="mem",
        description="Tier 1 disposable SQLite FTS5 (porter + trigram) search CLI for agent memory.",
        allow_abbrev=False,
    )
    parser.add_argument(
        "--project",
        help="Override project root (or its memory/ dir) instead of auto-detecting from cwd.",
    )
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_search = sub.add_parser(
        "search",
        help="Search project and/or global memory notes.",
        allow_abbrev=False,
    )
    p_search.add_argument("query", nargs="*", help="Search terms.")
    p_search.add_argument(
        "--scope",
        choices=("all", "project", "global"),
        default="all",
        help="Scope to search (default: all).",
    )
    p_search.add_argument(
        "--limit",
        type=int,
        default=5,
        help="Maximum number of results to return (default: 5).",
    )
    p_search.add_argument("--json", action="store_true", help="Output JSON.")

    p_list = sub.add_parser("list", help="List exact memory file paths with INDEX.md summaries.")
    p_list.add_argument(
        "scope",
        nargs="?",
        choices=("all", "project", "global"),
        default="all",
        help="Scope to list (default: all).",
    )
    p_list.add_argument("--json", action="store_true", help="Output JSON.")

    sub.add_parser("rebuild", help="Force-rebuild the disposable SQLite FTS5 cache.")

    args, unknown = parser.parse_known_args(argv)
    if args.cmd == "search":
        args.query = [*args.query, *unknown]
        if not args.query:
            p_search.error("the following arguments are required: query")
    elif unknown:
        parser.error(f"unrecognized arguments: {' '.join(unknown)}")
    cache_path = default_cache_path()

    if args.cmd == "list":
        roots = active_roots(args.scope, args.project)
        return cmd_list(roots, args.json)

    if args.cmd == "rebuild":
        roots = active_roots("all", args.project)
        with cache_lock(cache_path):
            con = open_db(cache_path, force_rebuild=True)
            try:
                for _scope, root in roots:
                    sync_root(con, root)
                count = con.execute("SELECT COUNT(*) FROM files").fetchone()[0]
            finally:
                con.close()
        print(f"Rebuilt {cache_path} ({count} notes indexed).")
        return 0

    if args.cmd == "search":
        roots = active_roots(args.scope, args.project)
        with cache_lock(cache_path):
            con = open_db(cache_path)
            try:
                for _scope, root in roots:
                    sync_root(con, root)
                results = search_memory(con, roots, " ".join(args.query), max(1, args.limit))
            finally:
                con.close()

        if args.json:
            print(json.dumps(results, indent=2))
            return 0

        if not results:
            print("No matches.")
            return 0

        for r in results:
            print(f"[{r['scope']}] {r['path']}:{r['line']} ({r['match']})")
            if r["snippet"]:
                print(f"  {r['snippet']}")
        return 0

    return 2


if __name__ == "__main__":
    sys.exit(main())
