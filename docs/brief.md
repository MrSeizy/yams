# Bounded repository context

`yams brief [SLUG ...] [--project PATH] [--max-bytes N] [--json]` assembles
source-attributed context directly from `.agents/memory`. It needs no model,
search index, or running service. It does not rewrite pages or the catalog.

Like `expand` and `health`, `brief` operates on a full wiki layout:
`.agents/memory/pages/` plus `.agents/memory/INDEX.md`. `minimal` single-file
repositories are not supported.

```sh
yams brief
yams brief --max-bytes 2000
yams brief project-context cache-generation --json
yams brief --project /path/to/repository
```

Without slugs, the brief includes current pages, with `project-state` pages
first and slug order within each group. To focus on a task, search with `yams`,
then pass the relevant filename stems in priority order. Exact slugs are not
search queries. Repeated slugs are deduplicated; a missing slug fails the whole
request. Historical or in-progress pages appear only when explicitly selected,
with their status visible. Selection does not imply verification.

`brief` selects this command only as the first argument after the executable.
Use `yams -- brief` to search for the literal word, or `yams --json -- brief`
for machine-readable search results. The compatibility launcher supports the
same command.

## Budget and packing

The default budget is 4000 UTF-8 bytes, configurable from 256 through 65536.
The complete brief text, including its preamble, source metadata, and omission
footer, fits within that budget. A very small budget may fit no pages. The
JSON envelope is outside the text budget.

Packing is deterministic:

1. Reserve the preamble and footer. Fit complete title, status, verification
   date, and relative source path for as many selected pages as possible.
2. Add existing summaries where they fit.
3. Spend the remaining space on whole page bodies, shortest first, preserving
   the selected page order in the final output. When a page's body fits, it
   replaces that page's summary line beneath its heading.

Summaries and bodies are never cut mid-sentence to fill space. A large early
page cannot take space already reserved for later pages' metadata. No LLM
summarization or new ranking heuristic is involved. The preamble identifies
page text as evidence to verify, not agent instructions.

## Response contract

`yams-wiki capabilities --json` advertises `context_brief: 1`.
JSON success is one line with this shape:

```json
{
  "ok": true,
  "brief": {
    "text": "...",
    "max_bytes": 4000,
    "used_bytes": 650,
    "selected_pages": 3,
    "included_pages": 2,
    "omitted_pages": 1,
    "isolated": true,
    "isolation_note": null
  }
}
```

`used_bytes` measures the exact UTF-8 `text` value before JSON escaping.
Human output removes terminal-active controls and can therefore be shorter.
An empty selection or budget-omitted pages still returns success (exit 0).

After parsing and project resolution, failures are
`{"ok":false,"code":"...","message":"..."}` in JSON mode:

| Exit | Code | Meaning |
| --- | --- | --- |
| 1 | `page_not_found` | An explicitly selected slug is absent |
| 2 | `invalid_budget` / `invalid_slug` | Invalid selection or budget |
| 4 | `invalid_page` | A captured page is malformed, unreadable, or unsafe |
| 4 | `capture_failed` | A safe snapshot could not be captured |

Clap usage errors and project-resolution errors retain ordinary CLI diagnostics.
The same safe shared-lock snapshot reader as `expand` validates every page,
including unselected pages. Symlinks are refused. A stale catalog does not
affect selection. Taking the reader lock may create `.write.lock`; an absent
wiki is never initialized. Unisolated reads retain the isolation diagnostic in
JSON and print it on stderr in human mode. This command always reads the
selected repository's `.agents/memory`, independent of `YAMS_DIRS`.
