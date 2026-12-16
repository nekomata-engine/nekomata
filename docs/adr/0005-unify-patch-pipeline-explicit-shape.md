# 5. Unify the patch pipeline on `PatchOpts::resolve()` with explicit envelope shape

Date: 2026-06-03

## Status

Accepted. Implemented on `feat/seq-synth-sequencer`. Builds on ADR 0002
(callback mixer), ADR 0003 (pattern namespace), and ADR 0004 (synth
namespace separation). Partly superseded by ADR 0021: the one-voice
**patch** is now an **instrument** of up to two Plaits-model parts. The
single reader and resolve seam this ADR set up still hold; see
Consequences.

## Context

There are two ways a synth voice reaches the callback mixer, and they were
built independently rather than through a shared seam:

1. **Direct** (`synth.sfx` / `synth.music`): the Lua table is read by
   `read_patch_opts` into a `PatchOpts` (all fields `Option`), then
   `PatchOpts::resolve(id, bus) -> Patch` applies defaults, clamps, builds
   the `SynthSpec`, and stamps the per-note-on voice id. `resolve()` is a
   real, tested seam.
2. **Pattern** (`pattern.play`): a *parallel* param type `SynthPatch` (a
   7-field subset — no `param`, `shape`, or `slide`), read by a *second*
   Lua-table reader `parse_patch`, then hand-assembled into a full `Patch`
   inline in the `session.rs` frame loop (~28 lines), re-deriving the
   envelope, spec, and shape that `resolve()` already owns.

This divergence carries three concrete problems:

- **Drift.** Envelope/spec/default logic is duplicated. A change to one
  path silently desyncs pattern voices from `synth.music` voices. The two
  Lua readers even ship *different defaults* (pattern: `decay 100`,
  `release 10`, `volume 0.5`, `sustain 0.0`; resolve: `decay 120`,
  `release 30`, `volume 1.0`, `sustain 1.0`).
- **A capability gap baked into the type.** `SynthPatch` cannot express
  `param`, `shape`, or `slide`. The ADR 0003 "track-default ⊕
  step-override" fx seam can therefore never reach those fields — it is
  structurally half-built.
- **Shape selected two different ways.** `synth.*` takes an **explicit**
  `shape` constant (default AHD; `sustain` is just an envelope field that
  AHD ignores). Pattern voices have **no `shape` field**; shape is
  *inferred* at dispatch as `sustain > 0 ? ADSR : AHD`. This inference is
  undocumented, contradicts the CONTEXT.md glossary (where shape is a
  first-class part of a Patch), and makes the percussive **DRUM** shape
  unreachable from patterns entirely.

The inference cannot simply be folded into `resolve()` as a default,
because `resolve()` deliberately defaults `shape` to AHD and ignores
`sustain`. Adding "infer ADSR when `sustain > 0` and `shape` is omitted"
would change `synth.*` semantics: a `synth.sfx({ sustain = 0.9 })` call
that today plays a harmless AHD one-shot would become a sustained ADSR
voice that never auto-releases (hangs until `synth.stop`). That is a worse
trade than a one-line example migration.

## Decision

**Collapse both paths onto the single `PatchOpts` type and the single
`PatchOpts::resolve(id, bus)` seam, and make envelope shape an explicit
patch field for patterns too.**

- **One param type.** Delete `SynthPatch`. Track patches and per-step
  overrides are `PatchOpts`.

- **One Lua reader.** Delete `parse_patch`. Pattern track / `patches`
  tables are read by the same `read_patch_opts` used by `synth.*`. One
  field set, one default set (resolve's).

- **Explicit shape, no inference.** Pattern track patches gain a `shape`
  field (`synth.AHD` / `synth.ADSR` / `synth.DRUM`), matching `synth.*`.
  The `sustain > 0 ? ADSR : AHD` inference at dispatch is removed.
  `resolve()` is left exactly as-is, so `synth.*` behavior does not change.

- **Merge at compile.** The track-default ⊕ step-override merge runs once
  at `pattern.compile` (per ADR 0003), baking a fully-merged `PatchOpts`
  into each `Step::Pitch`. The note's frequency (from the pitch core) is
  folded into that baked `PatchOpts.freq_hz`.

- **Dumb dispatch.** `NoteOn` carries one `Copy` `PatchOpts`. The frame
  loop reduces to `opts.resolve(id, bus)` then post — no envelope/spec/
  shape logic in the hot path.

## Consequences

- **Single seam, no drift.** All patch resolution lives in `resolve()`;
  the duplicate reader, param type, and inline builder are deleted.
  Patterns inherit `resolve()`'s test coverage instead of an untested
  inline builder.

- **Patterns gain `param`, `shape`, `slide` for free**, completing the ADR
  0003 step-override / fx seam additively rather than as a later
  re-architecture. DRUM becomes reachable from patterns.

- **Glossary-consistent.** Shape is now an explicit part of a pattern
  patch, matching the CONTEXT.md definition of Patch and Envelope shape.

- **Migration (in-tree only).** `examples/jumper.lua`'s pad gains
  `shape = synth.ADSR` (it relied on sustain-inference). Pattern patch
  default envelope shifts to `resolve()`'s defaults (e.g. `release`
  `10 → 30`); explicit values in jumper are unaffected. The pattern API
  has not shipped in a release, so breakage is limited to examples and
  early adopters.

- **Compile-time validation.** Patch param clamping now happens once at
  `_init` (dev hot-reload catches bad values) rather than per-note in a
  shipped game — the same production-safety posture ADR 0003 established
  for parse errors.

- **Baked memory cost.** Each pitched step stores a merged `PatchOpts`
  (~64 bytes). Negligible at the chiptune target; not a concern worth
  trading dumb dispatch for.

- **Superseded in part by ADR 0021 (instruments).** What a track or a
  `synth.*` call plays is an **instrument**: up to two parts, each a
  Plaits model with its own tone and modulators, not one waveform with
  `param`. The decision here carries over unchanged in shape: one Lua
  reader (`InstrumentOpts::from_lua_table`, which also reads a part's
  `shape`, now an error when it names no shape) and one resolve seam
  (`InstrumentOpts::resolve`) for every path, explicit `shape` with no
  inference, a merge at `pattern.compile` and a `Copy` note-on. The
  waveform `param` and the `SynthSpec` the resolve built are gone; a
  flat envelope now becomes a modulator aimed at the level.
