# Test results

What was run, on what, and what it gave. Only runs that happened are listed. Real client files are never written by
a test; each run below read them and worked on copies in memory.

## 2026-12-18: every map of four clients (`--map-check`)

`data-studio.exe --map-check <client>\data.sah`, a debug build, on one PC. The clients are the four the real-data
tests use (Episodes 4, 5, 6 and 8).

| Client | Maps | Fields | Dungeons | Refused | Places | Add 400 and take out | Move and move back | Exit |
|---|---|---|---|---|---|---|---|---|
| Episode 4 | 80 | 29 | 51 | 0 | 379,993 | 80 as before | 69 as before, 11 have no place | 0 |
| Episode 5 | 91 | 33 | 58 | 0 | 486,713 | 91 as before | 81 as before, 10 have no place | 0 |
| Episode 6 | 103 | 34 | 69 | 0 | 558,882 | 103 as before | 89 as before, 14 have no place | 0 |
| Episode 8 | 147 | 48 | 97 | 2 | 740,823 | 145 as before | 123 as before, 22 have no place | 1 |

- "As before": after the trial the copy is byte for byte the file.
- The table was run again with the day's last build and gave the same numbers.
- Each client took 2 to 3 seconds. The largest map holds 66,201 places in 5,961,519 bytes.
- Episode 8's two refused maps are `146.wld` and `147.wld`: the one name of their music list is the byte 0x01, and the
  client's reader refuses a control byte in a name. The exit code 1 is theirs.
- `Login2.wld` reads as a dungeon of 688 bytes naming `DUN_LOGIN_N.dg`, in every client that has it.

Loose folders, the same day:

| Folder | Start | Maps | Read | Refused | Failed |
|---|---|---|---|---|---|
| An Episode 8 client's `world`, 146 maps | `ep8` | 146 | 146 | 0 | 0 |
| A client's extracted `world`, 147 maps | `ep6` | 147 | 145 | 2 (the control byte, as above) | 0 |
| A private server's `world`, 132 maps | `ep6` | 132 | 127 | 5: bytes after the last list | 0 |
| The same folder | no episode | 132 | 0 | 127 read by both rules, 5 as above | 0 |

Without an episode named, a loose map that both rules read is refused and the refusal says to name one. The five
maps with bytes after their last list are refused by both rules; see `ROADMAP.md`, gap 1.

## 2026-12-18: the suites

| Run | Result |
|---|---|
| `cargo test --workspace`, no real data | 45 suites: 2,754 passed, 0 failed, 65 ignored (2,748 before this day's changes) |
| The program's own tests after the last review's changes, `cargo test -p data-studio --lib` | 1,033 passed, 0 failed, 13 ignored |
| The map reader's and writer's tests on the four real clients (`STUDIO_LEGACY_SAMPLES`), `cargo test -p studio-art world` | 93 passed, 0 failed |
| The program's own tests on the four real clients (run before the reviews' changes) | 1,026 passed, 3 failed |
| `npm run test:ui` | 1,234 passed, 0 failed |
| `cargo clippy --workspace --all-targets`, `cargo fmt --all --check`, `npm run typecheck`, `npm run build` | clean |

The three that failed compare the sample clients with counts written into the tests: Episode 6's index holds 40,122
entries where 40,121 are expected, its item list gives 50 rows where 47 are expected, and Episode 8 has no extracted
folder beside it. The sample client's files were last changed three days before the run; none of the three tests
touches a map.

## 2026-12-18: a place's position and yaw typed in its card (the program, run for real)

A debug build on the Episode 6 client, map 18 (a field of extent 1024), the 3D page, the Studio picture, with a
profile folder of its own. Nothing was saved.

| Step | What the page showed |
|---|---|
| A client NPC chosen | the card with X, Y, Z: 848.96, 3.64, 660.45; no yaw, as an NPC has no facing |
| X typed as 850, Enter | position 850, 3.64, 660.45; "1 edit of the client's map" |
| Z typed as `abc`, Enter | the field marked wrong, nothing kept; Escape put 660.45 back |
| Y typed as 5.5, the field left | position 850, 5.5, 660.45; "2 edits" |
| Undo, twice | 850, 3.64, 660.45, then 848.96, 3.64, 660.45 and "No edits" |
| A moving building chosen, yaw typed as 90, Enter | forward 0, 0, 1 became 1, 0, 0; its handle turned; "1 edit" |
| Undo | forward 0, 0, 1, yaw 0, "No edits" |

After a review the card was changed (a typed value is no longer dropped while an earlier one is being kept), and
the same build and map were run again:

| Step | What the page showed |
|---|---|
| Another client NPC chosen (row 42) | X, Y, Z: 853.09, 2, 803.14 |
| X typed as 860 and Y as 5, one straight after the other | 860, 5, 803.14; "2 edits of the client's map" |
| X typed as 860 again, Z as 803.14 again | still "2 edits" |
| Z typed as `abc` | the field marked wrong and says why; Enter kept nothing; Escape put 803.14 back |
| Z typed as 810, not entered, then another NPC clicked | "3 edits"; the other NPC unchanged; row 42 chosen again shows 860, 5, 810 |
| Undo, three times | "2 edits", "1 edit", "No edits"; 853.09, 2, 803.14 |

After a second review (a value the map refuses comes back to its field; a number too large for the file is marked),
once more: X typed as `1e39` was marked wrong and Enter kept nothing; X typed as 861.5 gave "1 edit" and Undo put
853.09 back.

Not run: a save of a typed value into a client, the same card on a dungeon map, and a typed value the map refuses
(none could be made to happen; the field's return of its text is read from the code only).
