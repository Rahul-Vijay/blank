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

## Where things always are

These are fixed by Blank, whatever layout you write:

- The top bar runs across the top of the window. At its left is Blank's mark,
  then `Today`, the pages and the lists as tabs; the open tab is marked with a
  line under it. `Today` comes first, then every page, then every list. The order
  within the pages and within the lists is set by `"order"` in each one's comment,
  lowest first; one with no `"order"` comes after those that have one. At the far
  right is the gear that opens Settings.
- On a list the person may add to, a `New row` line sits under the rows. An empty
  list offers a `New row` button in its empty state. Either opens the new-row form
  directly under the column names.
- The search field and `Filter` sit at the right end of a list's header line.
  Search narrows the rows to what matches as the person types. `Filter` opens the
  row of filters above the column names, where the chosen filters show as chips.
- A list split into processes (one with a `"scope"`) offers them beside its title:
  `All` first, then each process with its count, in the order of an enum's values
  or the alphabet. Saved views, when the list declares them, follow after a
  divider in the order the list gives them.
- A record opens beside its list in a window 1000 px wide or more: the list at the
  left, the record in a pane at the right with a line between them. Narrower than
  that, or opened from Today or from another record, it opens over the whole
  window with a back link at its top left.
- A record's actions sit under its title and the line below it, at the left, above
  its fields. The first action is the main button only when it is the only one.
  The first three show as buttons and any more under a three-dot menu.
- Today has two columns: the rows at the left, grouped under small headings, and
  the picked row's detail at the right. `Approve` (or `Approve 12` for a batch) is
  the one button in the right column, under the row's plan; once approved it is a
  quiet `Undo`. For a row that waits, needs a look or failed, a three-dot menu
  sits beside the row's name at the top of that column; its one item is `Delete`,
  which takes the row off Today for good.
- Notices appear in a stack at the bottom right of the window, just above the bar.
  A notice about a change made by hand, an action, or a new arrangement of a
  list's columns offers `Undo` at its right end. A notice that says things wait on
  Today offers `Show` instead.
- The bar at the bottom is the field where the person types a request.
- Settings opens over what the window shows when the person clicks the gear at the
  far right of the top bar; its back link at the top left returns to what was
  under it.
