# How screens are laid out

## Who decides

You arrange the screens of the workspace: how wide a column in a list or a field
in a form is, what sits beside what, what is grouped together, and how much room a
chart or a block gets. Blank draws exactly what you say with its own parts, and
decides only how a part itself looks: its type, colors, corners and the padding
inside it.

The frame is not yours to arrange: the top bar, the bar at the bottom, Today's two
columns, Settings, the first-run steps, and the pane a record opens in beside a
list.

A screen you have not arranged is drawn the plain way Blank draws it today: the
columns of a list share the width, fields stack in pairs, blocks of a page share
their row evenly. That default is often not good. Arrange the screens you build.

## How sizes are said

The same words say the sizes on every screen. Where each screen keeps its layout,
and the keys its items have, are in that screen's chapter (`lists`, `editing`,
`sheets`, `pages`).

- A layout is a list of **rows**, drawn top to bottom. A row is a JSON list of
  **items**, drawn left to right.
- An item may say `"width": <number>`: that many pixels wide, fixed.
- Or it may say `"grow": <number>`: its share of what the fixed items of the row
  leave over. `"grow"` is a positive number. An item that says neither has
  `"grow": 1`, so a row of plain items is split evenly.
- `"align"` is `"left"`, `"right"` or `"center"`, where a part has content to
  align: a list column, a number.
- `"height": <number>` gives a part that has no natural height its height in
  pixels: a chart, a board, a calendar.
- `"lines": <number>` gives a text field of several lines its number of lines.
- When the fixed widths of a row do not fit the window, its items wrap onto the
  next line in order. A list's columns are the exception: they do not wrap, and
  when the window is too narrow for every column the ones that do not fit are
  left out, as they are today.
- The gaps between items and between rows are the app's, not yours.

Blank reads a layout leniently. A key it does not know is ignored, and a value it
cannot read is skipped for that one item and the rest is still drawn.

One row with a fixed item and two sharing the rest, then one item of a given
height:

```json
[[{"width": 220}, {"grow": 2}, {"grow": 1}],
 [{"height": 180}]]
```

Each item also holds what that screen's chapter says it holds, such as a column
or a field; this example shows only the sizes. The first item is 220 px wide, and
the next two share what is left two shares to one. The second row has one item
180 px high.
