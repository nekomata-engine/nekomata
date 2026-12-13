# Animation editor UI: the tracks layout

Verdict from a throwaway UI prototype, 2026-12-13. The prototype is kept on
the branch `proto/animation-editor-ui` (`proto-animation-editor/`, run with
`just proto-anim <project-dir>`). It was built against bodystack's real sheet
and animations. The data model and playback follow ADR 0015.

## Question

What should the **animation editor** tab look like? Three structurally
different layouts were compared, each with the same data, playback and Lua
output:

- **A, Workbench:** animation list on the left, sheet in the middle, preview and
  Lua on the right, and a strip of frame cards along the bottom with inline ms
  and event fields.
- **B, Tracks:** one row per animation on a shared time ruler.
- **C, Table + code:** animations as tabs, frames as spreadsheet rows, and the
  Lua file as the largest panel.

## Verdict: B, Tracks

This replaces the three-region layout agreed during the design grilling,
which became variant A.

What B is:

- **Time is distance.** Each **animation** is a row on a shared ms ruler. An
  **animation frame** is a block whose width is its duration, showing its
  sprite and its ms.
- **Retime by dragging** a block's right edge, snapping to 10 ms, or 1 ms with
  Shift.
- **Animation events are flags** above the frame they belong to. Double-click
  a block or a flag to edit its event.
- **Everything plays at once.** Across the top, every animation in the
  **animation file** loops side by side from one shared clock, with its
  events flashing. Each row has a playhead. The transport (play/pause,
  restart, speed) and "all frames at N fps" / reverse sit next to them.
- **Row controls:** the mode toggle (loop/once), rename, duplicate, delete.
- **Sheet and Lua in a drawer** at the bottom. Picking cells inserts after the
  selected block (or appends), into the selected row.

## Notes for the real tab

- The prototype's time scale is fixed (0.5 px per ms). The real tab needs to
  zoom the time axis (mouse wheel, as the patch-editor research suggests for
  envelopes), or long `once` animations run off the edge.
- Rows with very short frames get blocks too narrow to show a thumbnail. A
  minimum block width, or showing only the index below some width, is needed.
- Seeing every animation play together was the clearest gain: idle and walk
  timing can be compared directly.
