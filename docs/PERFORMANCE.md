# Speed, measured

What was measured on 2026-12-21, how, and what it showed. Every number here came out of a run named below; nothing
is estimated. Run them again after a change that could move them, and replace the numbers.

## What it ran on

| | |
|---|---|
| Processor | Intel Core Ultra 9 290HX Plus, 24 cores |
| Memory | 95 GB |
| Graphics | NVIDIA GeForce RTX 5090 Laptop GPU; the displays report 1920 x 1080 |
| System | Windows 11 Pro 10.0.26300 |
| Build | release (`cargo tauri build --no-bundle`), the exe started on a copy of the test client |
| Window | 996 x 920 CSS pixels at scale 1: 16 table rows and 3 of 9 columns in view |
| Frame rate of the window at rest | 54 frames a second (18.6 ms a frame, 95th percentile 19.4 ms) |

The window ran at 54 frames a second with nothing happening, so 60 could not be shown on this display. "Frames lost"
below therefore counts frames that took two or more of those 18.6 ms, not frames over 16.7 ms.

## The test client

Made by the ignored test `write_a_big_made_up_client` (`src-tauri/src/commands/tables_speed_tests.rs`); nothing of a
real client is in it.

- An Episode 8 item mall of **65,535 products** (`DBItemSellData.SData` 27.1 MiB, `DBItemSellText_USA.SData`
  5.8 MiB), each with its own numbers and a name of 42 to 47 bytes in German, English, French, Spanish, Portuguese or
  Italian. 50 bytes is all the client shows of a product's name.
- **150,000 other files** in 500 folders, with names of about 48 characters, so the file list holds 150,002 entries.

**No table of the game holds 100,000 rows.** Every `.SData` reader uses the low word of the record count, and the
studio refuses a table of more than 65,535 records ("an SData holds 65535", `sdata/fields.rs`). A first try with
120,000 products was refused with those words. The table above is the largest a client can hold; the file list is
what goes past 100,000.

## How each number was taken

- **In the studio's own code** (no window): `speed_of_a_big_made_up_table`, release build. Each step is run 3 times
  unmeasured, then 30 times. A filter is asked with a word never asked before on every turn, because a word asked
  twice is answered from what the first left.
- **In the real window**, driven over the WebView's debugging port: time from the event that changes the page (a key,
  a click, a paste) to the frame after the page last changed, once it had been still for 250 to 400 ms. 3 unmeasured,
  then 30, unless another count is given. Every result was also checked: the rows shown hold the word typed.
- **Frames**: the time between `requestAnimationFrame` calls while the list is scrolled on every frame.

## Search and filter: key to painted result

| What | Before: median / p95 | After: median / p95 | Right rows |
|---|---|---|---|
| Find (Ctrl+K), a product by words of its name | 184 / 194 ms | **57 / 58 ms** | 33 of 33 |
| Find, a file by part of its name (150,002 files) | 180 / 196 ms | **57 / 58 ms** | 33 of 33 |
| Find, by a number | 183 / 187 ms | **58 / 59 ms** | 33 of 33 |
| Find, typed letter by letter 60 ms apart, from the last key (10) | not taken | 64 / 77 ms | 13 of 13 |
| Row filter, a word and digits (125 of 65,535 rows) | 234 / 238 ms | **60 / 62 ms** | 33 of 33 |
| Row filter, a word with an accent | 234 / 236 ms | **60 / 62 ms** | 33 of 33 |
| Row filter, typed letter by letter, from the last key (10) | 234 / 235 ms | 65 / 72 ms | 13 of 13 |
| File filter over 150,002 files (30 words before, 100 after) | 25 / 29 ms | 21 / 22 ms | 103 of 103 |

The target was a 95th percentile under 100 ms from the key to the painted, correct result, the wait before the
search included. Before, it was missed: Find waited 150 ms after a key and the row filter 200 ms before asking, while
the search and its painting took about 35 ms. Both waits are now 40 ms (`SEARCH_AFTER_MS` in `Find.tsx`,
`FILTER_AFTER_MS` in `useViews.ts`); `tests/ui/uiSpeed.test.ts` keeps them at 50 ms or less.

A late answer never shows: two texts set 5 ms apart ended on the second one's rows (Find and the row filter, once
each). Find runs one search at a time, and a text typed over meanwhile is not searched at all.

Cold, once each: the first file filter after the client's page opened took about 300 ms (the names of all folders
are read once); the first letter typed into the real Episode 8 item table's filter took 66 ms, the next ones 0.1 to
4 ms (`speed_of_save_and_filter`).

## The table of 65,535 rows

In the studio's own code, median / 95th percentile of 30:

| Step | Time |
|---|---|
| The client opened (once) | 191 ms |
| The table opened (once) | 481 ms; its first page 19 ms |
| A page of 300 rows from another place each time | 1.8 / 1.8 ms |
| Filter, two digits, never asked before (about 7,950 rows) | 3.2 / 3.6 ms |
| Filter, a word and digits, never asked before (125 rows) | 1.9 / 2.0 ms |
| Filter, a column rule such as `icon>=660` (about 17,450 rows) | 12.8 / 13.4 ms |
| An edit, then the first page sorted by price | 23.5 / 25.3 ms |
| An edit, then the first page sorted by name | 52.4 / 56.8 ms |
| The same order again, another page | 2.0 / 2.1 ms |
| Where a row stands in the sorted order | 2.3 / 2.5 ms |
| An edit of one cell | 0.001 / 0.002 ms |
| Saved into the change list (once) | 1,820 ms |

In the real window:

| Step | Samples | Median / p95 | Longest |
|---|---|---|---|
| The table opened from the Tables page until its rows are painted | 10 | 500 / 506 ms | 506 ms |
| Its tab closed | 10 | 51 / 63 ms | 63 ms |
| A click on the Name header (up, down, off) | 12 | 24 / 61 ms | 78 ms, the first |
| A jump to a far place (the scroll bar dragged) until its rows are filled | 30 | 21 / 24 ms | 26 ms |
| 1,000 lines pasted into one column | 1 | 56 ms | |
| 20,000 lines pasted | 1 | 184 ms | |
| 65,535 lines pasted | 1 | 485 ms | |
| Each paste undone (Ctrl+Z) | 1 each | 59, 58, 95 ms | |

Closed and opened again 13 times, the page's memory went up and down between 21 and 41 MB and did not grow.

## Scrolling

| What | Frames | Median / p95 | Longest | Lost | Over 100 ms | Rows seen empty |
|---|---|---|---|---|---|---|
| Table, 120 px a frame for 6 s | 330 | 18.2 / 19.3 ms | 21.1 ms | 0 | 0 | 0 of 33 looks |
| Table, 1,200 px a frame for 6 s | 329 | 18.2 / 19.9 ms | 23.4 ms | 0 | 0 | 0 of 32 looks |
| Table, 20,000 px a frame for 5 s (to its end) | 271 | 18.6 / 19.6 ms | 21.7 ms | 0 | 0 | 0 of 27 looks |
| 150,000 files, 120 px a frame for 5 s | 274 | 18.3 / 19.4 ms | 22.4 ms | 0 | 0 | not looked at |
| 150,000 files, 5,000 px a frame for 5 s | 276 | 18.1 / 19.0 ms | 19.8 ms | 0 | 0 | not looked at |

No frame took two frame times, in any run. The file-list rows are from the build before the waits were shortened;
nothing in that change touches scrolling.

## Stopping a job

An extraction of the whole test client (150,002 files) into a scratch folder, cancelled 400 ms after it started,
5 times: the cancel was answered in 1.7 to 2.3 ms, and the job said "cancelled" 34 to 39 ms after the cancel, with
267 to 295 files written and no progress report after its end.

## Memory

Highest working set over the whole session (the table opened 14 times, three pastes of up to 65,535 lines, the
150,002-file list filtered and scrolled): 470 MB for the studio's own process, 594 MB for the largest WebView2
process. Added over all seven processes the peaks come to 1,453 MB, though not all at the same moment. At rest at
the end: 887 MB in all.

## What was not measured

- **60 frames a second.** The window ran at 54 with nothing happening on this PC. No frame was lost against that.
- **A wide or maximized window.** The window was 996 pixels wide with the details pane open: 3 of the table's 9
  columns were in view. A wider window draws more cells in each frame.
- **A database.** No SQL Server or PostgreSQL was at hand, so there is no number for a remote database.
- **A cell edit in the grid.** This table opens a record in its form; a changed field there is a draft until Apply.
  The form opened in under 10 ms; the edit itself is timed only in the studio's own code.
- **Several pastes of each size.** The three large pastes were run once in each build.

## Running it again

```
STUDIO_SPEED_OUT=<an empty folder>   cargo test --release -p data-studio --lib write_a_big_made_up_client -- --ignored --nocapture
STUDIO_SPEED_BIG=<that folder>\data.sah   cargo test --release -p data-studio --lib speed_of_a_big_made_up_table -- --ignored --nocapture
STUDIO_SPEED_SAH=<a real client's data.sah>   cargo test --release -p data-studio --lib speed_of_save_and_filter -- --ignored --nocapture
```

The last one only reads the client. The window numbers need the release exe started on the test client with a
scratch profile and the WebView's debugging port open; the scripts that took them are not in the repository.
