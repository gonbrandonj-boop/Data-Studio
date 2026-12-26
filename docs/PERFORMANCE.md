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

## Limits for the crash journal, set before it was written

Set on 2026-12-21, before any code of the journal (ADR-03) existed, from the numbers above. They are limits, not
measurements: the measured numbers go under them when the journal is run. A limit missed fails the slice; it is not
a note. Same test client, same build settings, 3 unmeasured then 30, unless a count is given.

| What, with the journal on | Limit | Fails at | Compared with |
|---|---|---|---|
| An edit of one cell, in the studio's own code, written to the journal and flushed to Windows | 95th percentile adds 0.25 ms or less | more than 1 ms | 0.001 / 0.002 ms without |
| The slowest of those 30 edits, a sync to the disk running meanwhile | 5 ms or less | more than 16 ms (a frame) | not taken before |
| 65,535 lines pasted, in the studio's own code | 1.25 times the same paste without the journal, and 150 ms more at most | more than 1.5 times | taken first, in the same run |
| 65,535 lines pasted, in the real window, 10 times | 95th percentile 610 ms or less | more than 730 ms | 485 ms, once; taken again 10 times first |
| That paste undone | 1.25 times without | more than 1.5 times | 95 ms, once |
| A table opened, no journal kept for it | 5 ms more or less | more than 20 ms | 481 ms |
| 500 one-cell steps brought back after a stop | 250 ms or less | more than 1 s | nothing before |
| One step of 65,535 lines brought back | twice the paste itself or less | more than four times | the paste above |
| Saved into the change list (the journal starts again) | 20 ms more or less | more than 100 ms | 1,820 ms |
| The journal of one changed cell | 512 bytes or less | more than 4 KiB | |
| The journal of the 65,535-line paste | written down; a journal past 64 MiB stops, says so on the table until it is saved, and keeps what it holds (revised 2026-12-21: there is no whole copy to start again from, because the list of changes is read from the Undo steps) | | |
| Text typed and not entered, from the key to "kept" | 95th percentile 20 ms or less; one keep on its way at most | more than 50 ms | nothing before |
| The key to the painted letter while that keep runs | 5 ms more or less at the 95th percentile | more than 16 ms | not taken before |
| Find and the row filter, key to painted result | 95th percentile within 10 ms of the numbers above, and under 100 ms | more than 100 ms | 58 and 62 ms |
| Scrolling the table | no lost frame, none over 100 ms | any | 0 and 0 |
| The studio's own process, highest memory over the same session | 50 MB more or less | more than 150 MB | 470 MB |

### Measured: the journal in the table's own code, no disk

`cargo test -p studio-tables --release --offline -j 6 speed_of_the_journal_steps -- --ignored --nocapture`, on the
tree of 2026-12-21 over `de3194b` (not committed), a made-up item table of 50,000 rows. The sink counts the bytes
and sums them as the file would (CRC-32, eight bytes at a step) and writes nothing: the disk's share is not in these
numbers. The large steps are the median of 11 runs with and 11 without, turn about, so that what else the PC does
falls on both. Another build was running on the PC during the run.

| What | Without | With the journal | Limit | Verdict |
|---|---|---|---|---|
| One value typed, 2,000 times, 95th percentile | 0.0025 ms (14 columns), 0.0031 ms (100) | 0.0027 ms, 0.0021 ms | adds 0.25 ms or less | met |
| Its record | | 89 bytes | 512 bytes or less | met |
| 500 one-value steps brought back | | 0.37 ms, 0.45 ms | 250 ms or less | met |
| One column of all 50,000 rows set at once | 62.1 ms (14 columns), 77.2 ms (100) | 67.3 ms, 82.7 ms | 1.25 times, 150 ms more at most | met (1.08 and 1.07 times) |
| That step undone | 17.7 ms, 24.3 ms | 23.2 ms, 29.7 ms | 1.25 times; fails at 1.5 | **over the limit, under the failing line**: 1.31 and 1.22 times. It is 5.5 ms more in both; the step is written to the journal whole a second time when it is undone. Left as it is, and said here: a shorter note for an undo would need the journal to know which steps it already holds |
| That step brought back | | 23.0 ms, 27.1 ms | twice the step itself | met |
| Its record | | 3.4 MB (68 bytes a row) | written down | |

### Measured: the paste of 65,535 lines in the real window, the journal on

2026-12-22, the tree over `4a41333` (not committed), release build (`cargo tauri build --no-bundle`), the made-up
client above, a scratch profile for each session, the window 996 x 920 CSS pixels at scale 1. 65,535 lines of 8
letters pasted into the Description column from its first row, then undone. Timed in the page from the paste event to
the frame after the page last changed, once the first row showed the pasted value and the page had been still for
300 ms. Four sessions, each one paste and undo unmeasured, then three measured: 12 of each.

| What | Samples | Median / p95 | Longest | Limit | Verdict |
|---|---|---|---|---|---|
| 65,535 lines pasted | 12 | 477 / 557 ms | 557 ms | p95 610 ms or less; fails over 730 | met |
| That paste undone (Ctrl+Z) | 12 | 111 / 114 ms | 114 ms | 119 ms (1.25 times 95) or less; fails over 143 | met |
| The journal of one such paste | each session | 7,460,139 bytes (7.1 MiB, 114 bytes a line) | | written down | |
| The journal of its undo | each session | the same again | | written down | |

What differs from how the 485 ms was taken, so the two are not the same measurement: the window was minimized (it is
kept off the owner's screen), the paste was given to the page as a paste event with its text and not through the
system's clipboard, and the earlier paste was timed once. The paste without the journal was not taken again: this
build has no switch for it.

**Found by this run:** eight such steps fit the journal's 64 MiB and the ninth passes it, so after four pastes of
65,535 lines with their undos the table says "Crash recovery holds this table's steps up to here only: they passed
64 MiB. Save the table to start it again." with "Try again" and "Save a copy…". The steps before stay kept and the
table stays in use: that is the limit set above, seen. An undo is written whole a second time, which is half of it.

**Not taken yet:** every number with the disk in it (an edit with the file written, the slowest edit while a sync
runs, a save into the change list), every number of the window (the paste of 65,535 lines, typed text from the key
to "kept", the key to the painted letter, Quick edit's search), and the memory. They need the release exe, which
this worktree cannot build until its packages are there.

The numbers taken in the studio's own code come from `speed_of_the_journal`, beside `speed_of_a_big_made_up_table`.
The window numbers need the release exe and are taken the way the ones above were. All of this is one fast PC: the
limits that are a ratio hold on any PC, the ones in milliseconds only on this one.

## Eleven clients open at once: search and dependencies

Taken on 2026-12-22 in the real window, on the PC above, with eleven clients open in one studio. The eleven are
extracted folders holding only the game tables of three real clients (Episode 4: 8 tables, Episode 5: 9, Episode 6:
13), copied to eleven places; two of the eleven folders have the same name. Together: 317,426 records, 323,108
references and 1,052,659 texts.

**These are numbers of the debug build** (the studio's own part built for development, the page served unminified),
not of a release: a release is faster, so read them as upper limits. Each line says how it was taken.

| What | Measured | How |
|---|---|---|
| Opening one of the eleven | 27 to 55 ms each | the page's own open call, timed around it |
| Reading all eleven for "what uses this" and the text search, together | **2.3 s** from start to the last one done | all eleven started at once, as Find does |
| The same, each client by itself | 0.9 s (Episode 4), 1.1 to 1.2 s (Episode 5), 2.1 to 2.3 s (Episode 6) | each job's own clock; they overlap, so they add up to more than the 2.3 s |
| The window while the eleven are read | a 10 ms timer came at most 2.7 ms late (227 samples); a small call to the studio's own part took 2.8 ms in the middle, 17.5 ms at worst (46 samples) | a timer and a repeated call in the page for the whole 2.3 s |
| First record search after opening (the names of all eleven are read once) | 1.8 s | one call, timed |
| Record search by name over all eleven, any kind (`sword`) | 28 ms in the middle, 33 ms at worst | 15 calls, the answer of all eleven back in the page |
| The same, misspelt (`swrod`, `dragn`: found as "near") | 28 to 30 ms in the middle, 32 ms at worst | 15 calls each |
| By number (`item 1001`), one kind by name (`mob dragon`) | 9 ms and 7 ms in the middle, 11 ms at worst | 15 calls each |
| A word nothing has (`zzzzqq`) | 26 ms in the middle | 15 calls |
| Text search over all eleven (`dragon`, `potion`, `the king`) | 13 to 25 ms in the middle, 27 ms at worst | 15 calls each |
| Typed in Find: key to the final rows on screen | 63 to 94 ms the first time a text is typed, 9 to 25 ms when it was typed before | 7 different texts, 8 times each, the list read every 4 ms |
| Arrow down in Find with 1,100 rows found | 4.9 ms in the middle, 16 ms at worst | 30 presses |
| One client read again after an edit in it | 1.0 to 1.1 s; the other ten stayed as they were | one name changed in an Episode 6 table, then the search asked again |
| A table of a client merely opened after it was read | nothing is read again: what was read still holds | the index's serial before and after opening a table, same number |

**Memory**, the studio's own process (private bytes) and its WebView processes beside it:

| When | Studio | WebView (6 processes) |
|---|---|---|
| Started, nothing open | 7.5 MB | 275 MB |
| Eleven clients open, nothing read yet | 17.7 MB | 444 MB |
| All eleven read for dependencies and texts | 499 MB (about 44 MB a client) | 473 MB |
| After the record searches too (the names of all eleven) | 590 MB (about 8 MB more a client) | 281 to 433 MB |
| All eleven closed again | 70 MB | 437 MB |

What the run changed: Find drew every row it found. Eleven clients answer a common word with 1,100 rows, drawing
them held the page for 140 ms, and each arrow key took 42 ms (71 ms at worst). Find now draws the first 120 and
more as the list is scrolled or the keys go down it (`ROWS_DRAWN`); the same search holds the page for 20 ms and an
arrow key takes 4.9 ms. Ctrl+End still goes to the last row found: that one press draws them all and took 99 ms.

### The same eleven in the release build

Taken later on 2026-12-22 on the same PC with the release exe (`cargo tauri build --no-bundle`, 75.0 MB), which
runs its own built page. The same eleven folders (133 MB on the disk, 117 tables), two of them shown under one name
and told apart by their folders. Nothing but the page was used to take them: the keys were typed into Find and the
list was read every 3 to 5 ms; calls to the studio's own part were timed around the call. The window was minimized,
so nothing here is a number of painting.

| What | Measured | Samples and how |
|---|---|---|
| Reading all eleven for "what uses this" and the text search, together | **3.7 s** from the key to the last one read; each client by itself 1.8 to 3.6 s | once, after a fresh start; each job's own clock |
| The page while the eleven are read | a 5 ms timer came at most 15 ms late | for the whole 3.7 s |
| First record search after opening (the names of all eleven are read once) | 2.2 s to the first rows | once, after a fresh start |
| Typed in Find, a text never typed before, everything read: key to the list as it ends up | **80 to 88 ms in the middle, 91 to 95 ms at the 95th percentile**, 94 to 136 ms at worst | three sets of 82, 55 and 86 different texts (223), each typed once |
| The same while the texts of the eleven were still being read | 83 ms in the middle, 197 ms at the 95th percentile, 353 ms at worst | one set of 82 texts; the reading is the likely cause, it was not timed apart |
| The same, a text typed before | 7 to 23 ms in the middle, 12 to 51 ms at the 95th percentile; one text search of 20 took 113 ms | 9 texts, 20 times each |
| The studio's own part of a record search, all eleven asked together | 21 ms in the middle, 42 ms at the 95th percentile (46 KB of answer) | 20 different texts |
| One client read again after an edit in it | 552 to 603 ms; the page's timer at most 2 ms late | 5 edits of one Episode 5 item table |
| Cancel of a reading | answered in 1.8 to 4.3 ms; the reading had ended 8 to 27 ms after the click | 5 readings, cancelled 0 to 160 ms after they began |
| A question asked after a cancelled reading | reads the client again and answers in 0.63 s | once |

Of the 100 ms a key may take to its results, 40 are the wait before a search starts (`SEARCH_AFTER_MS`); the rest
is the search and the drawing of the first 120 rows. With eleven clients on this PC the 95th percentile is under
100 ms by 5 to 9 ms: a slower PC, or more clients, is over it.

**Memory in the release build**, the studio's own process (private bytes):

| When | Studio |
|---|---|
| Eleven clients open, nothing read yet | 13 MB |
| All eleven read for dependencies and texts | 587 MB (about 52 MB a client) |
| Its largest working set while all eleven were read at once | 2.6 GB |

The 2.6 GB is the eleven clients' tables decoded side by side for the few seconds of the reading; it is given back
after. What a PC with less memory does with eleven clients read at once was not tried.

One real Episode 5 client kept in `data.sah`/`data.saf` (read only), release build, three fresh starts:

| What | Measured |
|---|---|
| Read for "what uses this" and the text search | 0.77 to 0.83 s |
| The first answer of a record's files (the client's model and picture files are read once) | 1.29 to 1.40 s; after it 3 to 4 ms |
| The first answer of a record's maps (91 world files are read once) | 207 to 232 ms; after it 3 to 5 ms |
| Typed in Find, a text never typed before: key to the list as it ends up | 77 ms in the middle, 87 ms at the 95th percentile, 99 ms at worst (82 texts) |
| The same, a text typed before | 6 to 10 ms in the middle, 7 to 15 ms at the 95th percentile; one text search of 20 took 61 ms |

The release build is not faster than the debug build at reading a client (0.8 s against 0.7 s for this one): the
debug build already compiles the readers with optimisation, and the reading waits on the disk.

Not measured here: clients kept in `data.sah`/`data.saf` among the eleven (the one above was measured alone); an
Episode 8 client with its language files; more than eleven clients; a slow disk; a PC with less memory; painting
(the window was minimized).

### Turns at reading (2026-12-23)

The release build was made again after the code pages (`docs/ARCHITECTURE.md`, ADR-15) and measured the same way.
With the eleven clients opened and read through the page it now held 1.44 GB after the reading, where the earlier
build, run again the same day, held 0.59 GB. What was found:

- Nothing more is kept. Closing the clients gave the memory back (47 MB), and one client read alone keeps what it kept
  before (49 MB with its index, a few MB more with its names).
- The room is what eleven sets of decoded tables took for a few seconds. The names of the records are small texts
  made while those tables are in memory, and they stay scattered through that room, so the process cannot give it
  back. How much stays depends on the order of the readings: 0.58 to 0.79 GB when the index was built first, 1.2 to
  1.3 GB when each client's code page was asked first, which is what the page does since the code pages.
- Read one client at a time, the same eleven took 0.73 GB at most and kept 0.64 GB, but 9.7 s instead of 2.1 s.

So at most three clients are now read whole at a time (`src-tauri/src/turns.rs`, `AT_ONCE`); the others wait their
turn, and a reading that is stopped while it waits reads nothing. One, two or three open clients read as before.
Tried by the studio's own part alone before it was built in: two at a time 6.2 s and 0.83 GB at most, three 4.6 s and
1.04 GB, four 4.8 s and 1.16 GB, all eleven at once 2.1 s and 2.1 to 2.7 GB.

The release build with the turns (75.5 MB), the same eleven clients, opened and read through the page, twice:

| What | All eleven at once (before) | Three at a time (now) |
|---|---|---|
| Reading all eleven for "what uses this" and the text search, from the key to the last one read | 3.1 s | 4.9 and 5.7 s |
| Each client by itself | 1.5 to 3.0 s | 0.5 to 1.5 s |
| The eleven readings' own time, added up | 26 s | 11 s |
| The page while they are read: a 5 ms timer at most late by | 4 ms | 6 and 8 ms |
| The studio's largest working set meanwhile | 2.76 GB | 1.05 and 1.06 GB |
| The studio's private bytes after the reading | 1.44 GB | 0.80 and 0.88 GB |
| Typed in Find, a text never typed before, everything read: key to the list as it ends up | (earlier build: 80 to 88 ms in the middle, 91 to 95 ms at the 95th percentile) | 79 to 84 ms in the middle, 88 to 91 ms at the 95th percentile, 90 to 101 ms at worst (223 texts in three sets) |

The first search over eleven clients waits about two seconds longer than it did; the memory it takes meanwhile is
less than half. With eleven clients only opened, before anything is read, the studio now holds about 245 MB where
it held 13 MB: a client's large tables are read once when it opens, to tell its code page from their texts (0.45 to
0.6 s a client, 130 MB while one is read), and what stays is room, not tables. That reading is not held to the
turns: it is asked from many places, some of which hold a table open while they ask.

Not measured again on this build: the rows of the table above this section that are not in this one (a text typed
before, the studio's own part of a record search, a client read again after an edit, Cancel).

## Forms and the texts sheet (release build, 2026-12-23)

The release build on a disposable copy of the Episode 6 sample, one client open, driven by clicks and keys on the
page and timed by when the page changed. One run; the build is the tree of that day but for one line of the page
changed after it.

| Table | Opened from Find | Fields in its form | Form opened, first | Form opened, 10 more (median, most) | Apply and close, 7 times (median, most) |
|---|---|---|---|---|---|
| Item.SData | 315 ms | 50 | 331 ms (the form's code is loaded then) | 13 ms, 19 ms | 24 ms, 35 ms |
| Monster.SData | 71 ms | 72 | 8 ms | 12 ms, 14 ms | 24 ms, 35 ms |
| NpcQuest.SData | 183 ms | 61 | 11 ms | 13 ms, 15 ms | not taken: the value the script typed was refused |
| Skill.SData | 169 ms | 92 | 16 ms | 14 ms, 17 ms | 23 ms, 36 ms |
| Cash.SData | 50 ms | 56 | 17 ms | 14 ms, 16 ms | 26 ms, 30 ms |

| Texts sheet | Texts | Opened |
|---|---|---|
| Monsters | 5,047 | 119 ms (432 ms the first time in a window) |
| Items | 47,370 | 1,155 ms |
| NPCs and quests | 40,629 | 587 ms |
| System messages | 1,607 | 23 ms |

A text typed in the monsters' sheet has the studio's answer (its bytes, what refuses it) 634 ms after the key at the
median of 7, 652 ms at most; 350 ms of that is the wait for typing to rest.

## A large stroke and the picture beside it (2026-12-23)

A stroke's pixels are kept on disk before its command answers, so that a studio that stops loses none. Until
M7.2 they were written while the one lock all open pictures share was held: every other picture waited for the
disk. Now the stroke is made under that lock and written after it is let go, in the order the strokes were made
(`step_write.rs`).

Measured in the studio's own code, not in the window: a picture of 2048x2048 made up for the test, one stroke over
all of it (16 MiB of pixels), and a 2x2 stroke of a second open picture begun 15 ms into the large one. Three rounds
each, run three times; this PC's SSD; the workspace's `dev` profile, which is optimized.

| | before | after |
|---|---|---|
| the large stroke, until it answers | 62 to 64 ms median, 89 ms at most | 61 to 62 ms median, 100 ms at most |
| the small stroke of the other picture, until it answers | 48 to 52 ms median, 79 ms at most | 21 to 22 ms median, 43 ms at most |

Before, the small stroke waited for all that was left of the large one. After, it waits for the part that is made in
memory (the changed rectangle is found and the pixels before and after are copied: about 37 ms here) and no longer
for the disk. That part is still done with the lock held: it reads and changes the picture itself.

What is held fixed by a test and not by a number: with the large stroke's write stopped where it begins, another
picture is painted, undone and looked at and answers; the large picture is drawn with its stroke; a second stroke
of it is made and waits its turn; both are on disk in the order they were made when they answer
(`another_picture_answers_while_a_strokes_pixels_go_to_disk_and_the_strokes_keep_their_order`).

Not changed, and not measured: bringing kept strokes back writes them all under the lock, once; a clip's steps and a
model's steps are written under their own locks as before (a clip's step is a few bytes; a model's replacement
step holds a whole mesh file).

### The same in the real window (debug build of the final M7.2 tree, 2026-12-23)

Two models of the Episode 6 sample open, each with its picture: one 512x512, one 256x256. A stroke with the widest
brush over the whole 512x512 picture (262,144 pixels changed), made three times; while each is kept, the other
picture is asked for itself again and again. One run, three strokes; times are from the command sent to its answer.

| | |
|---|---|
| the other picture answering with nothing else happening, median of 7 | 4.2 ms |
| the large stroke, until it answers | 44, 37 and 35 ms |
| the other picture while the large stroke is made and kept, slowest answer of each round | 13.4, 11.7 and 14.6 ms |

The three strokes are one kept file of 3.1 MB. Escape takes a stroke back before it is a step; Undo takes the last.

## A model opened and closed 36 times (debug build of the final M7.2 tree, 2026-12-23)

One item model of the Episode 6 sample and its picture, opened in the editor and closed, 36 rounds in one window;
read after each twelve. The page's own memory is what its script engine reports; the studio's and the web view's
are the working sets Windows reports (the web view is six processes).

| | start | after 12 | after 24 | after 36 |
|---|---|---|---|---|
| the page's script memory, MB | 18.9 | 20.6 | 20.9 | 21.0 |
| the studio's process, MB | 74.1 | 121.5 | 123.3 | 120.8 |
| the web view's processes together, MB | 560.1 | 459.4 | 479.5 | 500.9 |
| canvases, page nodes, open tabs | 0, 5,933, 2 | | | 0, 5,933, 2 |

The page and the studio level off after the first twelve rounds (+1.7, +0.3, +0.1 MB and +47.4, +1.8, -2.5 MB). The
web view's processes did not within 36 rounds: about 20 MB more in each of the last two twelves, after falling by
100 MB in the first. Whether that is the graphics process keeping what it may give back later, or something held,
was not found out; a longer run is owed. After the last close both documents are gone from the studio (asking for
them is refused by name).

One drag of a handle with 600 pointer moves: no command sent while moving, one step sent at release; the page's
memory grew by 0.8 MB while the button was held.

## A scene opened, edited and closed 120 times, and the same time spent idle (debug build, M7.3, 2026-12-24)

The longer run the section above owed. One round: a new scene, a box, all its points moved by a typed number in the
editing view, a subdivision modifier, the tab closed with "Discard and close"; about 4.8 seconds a round, 120 rounds
in one window, read after every twenty at the same point of the round. Beside it a second run: the same window
opened the same way and then left alone for the same 578 seconds, read at the same times. The page's own memory is
what its script engine reports after two collections; the others are the private memory Windows reports, each kind
of process apart. All in MB.

| 120 rounds | start | after 60 | after 120 | change, all | change, last 60 |
|---|---|---|---|---|---|
| the page's script memory | 13.9 | 14.8 | 15.1 | +1.2 | +0.3 |
| the studio's process | 7.4 | 7.5 | 7.7 | +0.3 | +0.2 |
| the web view's page process | 115.9 | 119.8 | 120.8 | +4.9 | +1.0 |
| the web view's graphics process | 313.5 | 268.7 | 272.0 | -41.5 | +3.3 |
| the web view's other processes | 60.9 | 62.2 | 62.5 | +1.6 | +0.3 |
| memory on the graphics card, as Windows counts it | 220.5 | 180.4 | 183.5 | -37.0 | +3.1 |
| page nodes, canvases | 278, 0 | 278, 0 | 278, 0 | none | none |

| idle, the same 578 s | start | end |
|---|---|---|
| the page's script memory | 9.0 | 9.1 |
| the studio's process | 7.1 | 7.2 |
| the web view's page process | 76.2 | 70.0 |
| the web view's graphics process | 168.9 | 168.3 |
| memory on the graphics card | 112.4 | 112.4 |

What it shows: over the last 60 rounds the page gained 0.3 MB and its process 1.0 MB, that is 5 and 17 KB a round,
against 0.9 and 3.9 MB in the first 60: the growth flattens. The graphics process and the card went down by 40 MB
in the first 60 rounds and moved by a few MB up and down after (275.5, 286.1, 272.0 at rounds 80, 100, 120): no
trend either way in this run. The number of page nodes and of canvases is the same at every reading. What it does
not show: a round with a large mesh or a picture, more than one scene open at a time, and whether the small gain
of the page would end in a longer run. The production build is the next section, kept apart.

Measured once while the tool was built and not again on the final build: a lasso with "Only what is seen" on a mesh
of 124,500 triangles took between 1 and 3 seconds; without it the same outline answered at once. A soft drag shows
its preview 140 ms after the pointer rests, by design.

## The same rounds in the production build (final M7.3 tree, 2026-12-24)

The build `cargo tauri build --no-bundle` makes from the final tree, in a window and a profile of its own, the
hardware of the table at the top. The scene of a round is small: one box of 8 points and 12 triangles, moved in
the editing view, with a subdivision modifier (48 triangles drawn). Three runs: 120 rounds, the same 577 seconds
idle, and 240 rounds in which the run also counted the drawing contexts the page still holds (each context a
canvas is given is noted weakly by the run, the studio's code unchanged, and counted after two collections). MB.

| 120 rounds | start | after 60 | after 120 | change, all | change, last 60 |
|---|---|---|---|---|---|
| the page's script memory | 7.1 | 8.2 | 8.4 | +1.3 | +0.2 |
| the studio's process | 9.2 | 9.3 | 9.3 | +0.1 | 0.0 |
| the web view's page process | 73.3 | 81.2 | 83.2 | +9.9 | +2.0 |
| the web view's graphics process | 279.9 | 266.1 | 358.8 | +78.9 | **+92.7** |
| the web view's other processes | 57.5 | 59.2 | 62.6 | +5.1 | +3.4 |
| memory on the graphics card | 209.4 | 193.1 | 200.3 | -9.1 | +7.2 |
| page nodes, canvases | 311, 0 | 311, 0 | 311, 0 | none | none |

That run **failed its own limit** for the graphics process (under 0.3 MB a round over the second half): 266, 303,
331 and 359 MB at rounds 60, 80, 100 and 120. The idle run beside it stayed where it was (script memory 2.9 and
2.9, the studio 7.4 and 7.3, the page process 38.2 and 37.1, the graphics process 177.4 and 176.6, the card 120.0
and 119.9). So the rounds were run again, twice as long, with the contexts counted:

| 240 rounds | start | 40 | 60 | 80 | 120 | 180 | 240 |
|---|---|---|---|---|---|---|---|
| the page's script memory | 7.1 | 8.0 | 8.2 | 8.3 | 8.4 | 8.5 | 8.6 |
| the studio's process | 8.5 | 8.5 | 8.9 | 8.8 | 8.8 | 8.8 | 8.8 |
| the web view's page process | 70.5 | 77.9 | 79.0 | 78.5 | 77.9 | 78.2 | 78.9 |
| the web view's graphics process | 314.8 | 234.9 | 314.0 | 226.9 | 264.9 | 282.3 | 277.4 |
| memory on the graphics card | 220.6 | 163.4 | 158.6 | 156.5 | 180.6 | 201.8 | 183.7 |
| drawing contexts made so far | 10 | 90 | 130 | 170 | 250 | 370 | 490 |
| of them still held by the page | 0 | 0 | 0 | 0 | 0 | 0 | 0 |

What stabilized: the page's script memory (+0.2 MB over the last 120 rounds), the studio's process (none), the
page process (+1.0), the page's nodes and canvases (the same at every reading), and the drawing contexts: of 490
made, the page held none at any reading, so the studio lets every one go. The graphics process did not grow over
240 rounds (264.9 at round 120, 277.4 at 240). What stays unexplained: that process moves by up to 90 MB between
two readings twenty rounds apart, down and up (314.8, 234.9, 314.0, 226.9), in the production build more than in
the debug build. The 93 MB of the first run lie inside that swing, and the second run did not repeat them; what
the web view's graphics process keeps and gives back by itself was not looked into further. Peak of what was
read: script memory 8.6, the studio 9.3, the page process 83.2, the graphics process 358.8, the card 220.6.

**How long each part of a round takes** (production build, 40 rounds from a cold start, none before the count).
Each figure is from the click or key to the result seen on the page, and includes the run's own pauses round a
click (about 0.33 s) or a key (about 0.14 s): a figure at that floor means "within the pause", not that the
studio needed that long.

| Part | first (cold) | median | 95th | longest |
|---|---|---|---|---|
| a new scene, to its view drawn (click) | 439 ms | 347 | 351 | 439 |
| a box added, to its row (click) | 346 | 346 | 359 | 359 |
| the editing view opened, to its view drawn (key) | 140 | 140 | 142 | 142 |
| all points moved by a typed number, to the step made (key) | 138 | 141 | 142 | 335 |
| Done, to the scene back (click) | 347 | 347 | 361 | 371 |
| a subdivision modifier, to its row (click) | 345 | 347 | 361 | 364 |

Above the floor: the first scene after a start (about 90 ms more than a later one) and one step of the 40 (about
0.2 s more). Between two frames of the page there was never more than 100 ms in those 40 rounds. A round took
4,597 ms at the median, 4,657 at the 95th percentile and 4,890 at the longest in the 120-round run (4,614 mean,
4,798 longest in the debug build); most of a round is the run's own waiting, so these say that no round hung, not
how fast the studio is.

Not measured: a large scene (these rounds hold 12 triangles; the limits of a stack are set in triangles, and a
lasso on 124,500 triangles is above), a stack being cancelled while it is built, the same on a slower PC, and the
window on the screen (it stayed minimized, as every test window does).

## What was not measured

- **60 frames a second.** The window ran at 54 with nothing happening on this PC. No frame was lost against that.
- **A wide or maximized window.** The window was 996 pixels wide with the details pane open: 3 of the table's 9
  columns were in view. A wider window draws more cells in each frame.
- **A database.** No SQL Server or PostgreSQL was at hand, so there is no number for a remote database.
- **A cell edit in the grid.** This table opens a record in its form; a changed field there is a draft until Apply.
  The form opened in under 10 ms; the edit itself is timed only in the studio's own code.
- **Several pastes of each size.** The three large pastes were run once in each build.
- **The forms and the sheet with eleven clients open, on Episodes 4 and 5, and more than once.** The table above is
  one run on one client.
- **Putting texts into the change list, and a paste of a whole sheet.** Run in the window for what they do, not timed.

## Running it again

```
STUDIO_SPEED_OUT=<an empty folder>   cargo test --release -p data-studio --lib write_a_big_made_up_client -- --ignored --nocapture
STUDIO_SPEED_BIG=<that folder>\data.sah   cargo test --release -p data-studio --lib speed_of_a_big_made_up_table -- --ignored --nocapture
STUDIO_SPEED_SAH=<a real client's data.sah>   cargo test --release -p data-studio --lib speed_of_save_and_filter -- --ignored --nocapture
```

The stroke beside another picture:

```
cargo test -p data-studio --lib a_large_stroke_and_a_small_one -- --ignored --nocapture
```

The last of the three above only reads the client. The window numbers need the release exe started on the test client with a
scratch profile and the WebView's debugging port open; the scripts that took them are not in the repository.
