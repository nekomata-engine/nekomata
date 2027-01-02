# Handoff of spec #734, 2027-01-02

Work stopped at Andrea's request, to go on with a session on their PC. Not merged, no pull request, no comment on GitHub.

| Ticket | Branch | Last commit | State |
| --- | --- | --- | --- |
| #735 | nekomata `claude/3d-prototype` (never merged) | `f3589579`, then this folder | Built. Needs a run on a real graphics card. Comment not posted: `735-comment.md` |
| #739 | nekomata `spec734/739` | `67ce4b6e` | Built. Full checks passed on both Lua flavors |
| #738 | nekomata `spec734/738` | `23d3ed5a` | UNFINISHED: see below |
| #738 | sola-raylib `claude/project-thread-mvczua` | `12aefe5` | Goes with the line above |
| #738 | raylib `claude/project-thread-mvczua` | `8c2d7117` | Goes with the line above |
| #736, #740 | none | | Not started |

The integration branch, `claude/project-thread-mvczua`, is `main` at `54cf2bf9`: nothing is merged into it yet.

## #738, what is left
1. `Cargo.lock` still points at the old sola-raylib, so the web and Android builds don't link from a fresh clone. Put commit
   `12aefe5` in it for `sola-raylib` and `sola-raylib-sys`; `Cargo.toml` stays on `fix/web-touch-bounds`.
2. Run `just ok`. It was stopped half way. Passed: the main lua55 tests (3137), the misc lane (changelog, cfg, Lua lint).
   Not finished: lua55 integration tests and rustdoc, the one test that root can't run, and the LuaJIT lane.
3. The implementer was stopped before its report. Check every criterion of the ticket yourself, don't assume them. Its
   commit messages and the pictures in the project's files, `es3/`, say what it did. `738-scripts/stress.log` has web stress
   test runs, old and new, from a software driver. Andrea's phone check is open: `es3/stress-test-es3-android.apk`.
4. Merge order: raylib, then sola-raylib, then nekomata, with merge commits.

## Next
- Andrea's PC: run `goal-1080p.sh` and `goal-720p.sh` of `3d-engine-prototype/step-1/nekomata-3d-prototype-linux.zip`, then
  put the frame time in #735's comment.
- Merge `spec734/739` and `spec734/738` into the integration branch. Both edit `CLAUDE.md` and `src/session.rs`, among others.
- #740: `interface-scale.md`. It may need little code; the implementer only read it.
- #736: `r3d-port.md`. Check first how many colour targets WebGL 2 and the S23 allow: R3D writes 6, ES 3 promises 4.
- Code review of the integration branch, one pull request for #738, #739 and #740, then stop for Andrea's decision (#737).

## Decisions made while building
- #735: R3D is copied in at `bb4a7597`, two commits after the one the spec names, behind the cargo feature `proto3d`.
- #739: a game larger than its window shrinks to fit, smoothed (it was cropped). Script errors are drawn over the window.
  The scale rule's home is `src/ui_scale.rs`.
- #738: on the web, `gfx.tri_batch` has a 24-bit depth buffer instead of 16. A game's `#version 100` fragment shader gets a
  vertex shader of the same version from the engine.
- One pull request for #738, #739 and #740; the prototype keeps its own branch.

## Open question for Andrea
In narrow upright games such as 180x320, "Wipe save data and restart the game?" is cut off on both sides, as it is today.
Wrapping it there too is a one-line change, but the ticket says that nothing may change at small sizes.

## In this folder
`README.md` is the brief the helpers had; its paths are the cloud container's. `738-scripts/` and `735-scripts/` are scratch
scripts with the same paths. `735-es3-shaders/` has the scene's shaders, edited to compile on ES 3, and how they were made.
