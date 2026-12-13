# 14. Pattern files link patch files through `require`

Date: 2026-12-13

## Status

Accepted.

## Context

Each track of a pattern needs a patch. A **pattern file** could either
copy its patches' fields into itself or point at **patch files**. Pattern
files are owned by the pattern editor: it reads one by running it and
saves by rewriting it whole. Plain data is the only thing it can keep
through that cycle.

## Decision

A pattern file names each track's patch with `require("patches.<name>")`:

```lua
patches = { bass = require("patches.bass"), lead = require("patches.lead") }
```

That call is the one non-data form a pattern file may contain. When the
editor runs a file to read it, it provides only the `synth` constants and
a `require` restricted to `patches.*`. Any other call fails with a clear
message, and the editor opens that file read-only instead of flattening
it.

- **Sharing is the point of having patch files.** One bass patch used by
  three patterns and a sound effect is edited once, in the patch editor,
  and every user hears the change. With copies, tweaking a patch later
  would silently miss every pattern saved before.
- **One named exception is easy to check.** Allowing exactly one call,
  with a fixed prefix, keeps "plain data" enforceable.

## Considered options

- **Copy the patch fields into the pattern file.** Keeps the file pure
  data, but copies drift, and the patch editor can no longer tell which
  patterns a patch affects.
- **Inline patches allowed alongside links.** Rejected to keep one model:
  every track's patch is a patch file. "Save as new patch" covers a
  one-off.

## Consequences

- Renaming a patch file updates the links in every pattern file. `require`
  calls in hand-written game code don't change, so the editor warns.
- A pattern only ever changes sound through its patch files. The pattern
  editor never edits a patch itself; it reloads patch files when the
  patch editor saves them.
