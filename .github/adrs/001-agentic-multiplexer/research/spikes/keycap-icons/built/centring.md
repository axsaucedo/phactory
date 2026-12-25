How far the middle of each is from where it should be, in pixels, right and down, as the shader draws it (`sheet.py`): a sign from the middle of its tile, a folder from the middle of its 2 cells, and a number from the middle of the front of its folder. What covers part of a pixel counts as that part.

| | at 23 | at 15 |
|---|---|---|
| 1 | +0.0, +0.0 | +0.0, +0.0 |
| 2 | +0.0, +0.0 | +0.0, +0.0 |
| 3 | +0.0, +0.0 | +0.1, +0.0 |
| 4 | +0.0, +0.0 | +0.0, +0.0 |
| 5 | +0.0, +0.0 | +0.0, +0.0 |
| 6 | +0.0, +0.0 | +0.0, +0.0 |
| 7 | +0.0, +0.0 | +0.0, -0.1 |
| 8 | +0.0, +0.0 | +0.0, +0.0 |
| 9 | +0.0, +0.0 | +0.0, +0.0 |
| new | +0.0, +0.0 | +0.0, +0.0 |
| automations | +0.0, +0.0 | +0.0, +0.0 |
| projects | +0.0, +0.0 | +0.0, +0.0 |
| by project | +0.0, +0.0 | +0.0, +0.0 |
| by tab | +0.0, +0.0 | +0.0, +0.0 |
| settings | +0.0, +0.0 | +0.0, +0.0 |
| keys | +0.0, +0.0 | +0.0, +0.0 |
| search | +0.0, +0.0 | +0.0, +0.0 |
| pin | +0.0, +0.0 | +0.0, +0.0 |
| folder, closed | +0.0, +0.5 | +0.0, +0.0 |
| 1 on a folder, closed | +0.0, +0.0 | +0.1, +0.0 |
| 2 on a folder, closed | +0.0, +0.1 | +0.0, +0.0 |
| 3 on a folder, closed | +0.0, +0.1 | +0.0, +0.0 |
| 4 on a folder, closed | +0.0, +0.1 | +0.0, +0.0 |
| 5 on a folder, closed | +0.0, +0.1 | +0.0, +0.0 |
| 6 on a folder, closed | +0.0, +0.1 | +0.0, +0.0 |
| 7 on a folder, closed | +0.0, +0.0 | +0.0, -0.3 |
| 8 on a folder, closed | +0.0, +0.1 | +0.0, +0.0 |
| 9 on a folder, closed | +0.0, +0.0 | +0.0, +0.0 |
| 10 on a folder, closed | +0.1, +0.1 | +0.1, +0.0 |
| 12 on a folder, closed | -0.1, +0.1 | +0.0, +0.0 |
| folder, open | -0.5, +0.0 | +0.0, +0.0 |
| 1 on a folder, open | +0.1, +0.0 | +0.2, +0.0 |
| 2 on a folder, open | +0.1, +0.0 | +0.1, -0.1 |
| 3 on a folder, open | +0.1, +0.0 | +0.1, -0.1 |
| 4 on a folder, open | +0.0, +0.0 | +0.0, +0.0 |
| 5 on a folder, open | +0.1, +0.0 | +0.0, -0.1 |
| 6 on a folder, open | +0.1, +0.1 | +0.1, -0.1 |
| 7 on a folder, open | +0.1, -0.1 | +0.1, -0.1 |
| 8 on a folder, open | +0.1, +0.0 | +0.1, -0.1 |
| 9 on a folder, open | +0.1, +0.0 | +0.1, -0.1 |
| 10 on a folder, open | +0.1, +0.0 | +0.2, -0.1 |
| 12 on a folder, open | +0.0, +0.0 | +0.1, -0.1 |

The furthest at 23: 0.50 pixels (folder, open).

The furthest at 15: 0.26 pixels (7 on a folder, closed).
