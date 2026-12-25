# Player and canvas

The player in the middle shows the frame at the playhead. Pictures and text can be edited in the frame itself.

## Play

**Space** plays or pauses. The buttons jump to the start or the end. The pickers under the player change the aspect
ratio and the frame rate of the project.

## Move, scale, rotate

- **Click** the frame to select the topmost picture or text under the pointer.
- **Drag** it to move it. Blue guides appear when it snaps to the edges or the center of the frame. Hold **Alt** to move
  freely.
- **Drag a corner**, or scroll / pinch over it, to scale it around its center.
- **Drag the ↻ handle** (under the box, or above it near the bottom edge) to rotate it. It snaps to right angles; hold
  **Shift** to turn in 15° steps.
- **Arrow keys** nudge it 1 pixel; with **Shift**, 10 pixels.

A label shows the position, size or angle while you drag. Each drag is one undo step.

Text moves and scales the same way: dragging a corner or scrolling changes its font size, which the
[inspector](inspector.md) shows too (6 to 300). Text does not rotate. Its box follows the text as it is drawn; right
after you change the words or the font it may be off for a moment, until the player shows the new frame.

## Exact values

The inspector's **Transform** section has the same values as fields: scale, X/Y position from the center, rotation,
and six align buttons.

## While paused

After an edit, the picture updates as soon as the video is decoded again (a fraction of a second). While you drag, it
keeps following the newest position.
