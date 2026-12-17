# Script steps: ABI and sandbox

A recipe step of kind `script` carries code in one of two languages (`Lang::Rhai` or `Lang::Wasm`, serialized as
`"rhai"` / `"wasm"`). The host calls `decode` to turn stored bytes into plaintext and, when the script has one,
`encode` to turn plaintext back. Scripts are untrusted: they see only the inputs below, never files, the network,
processes, the environment or a clock.

## Entry points (crate `studio-script`)

```rust
decode(code: Code, inputs: &Inputs, limits: &Limits, sink: Option<&mut dyn Write>) -> Result<Output, ScriptError>
encode(code: Code, inputs: &Inputs /* with input = Some(plaintext) */, limits: &Limits) -> Result<Output, ScriptError>
encode_to(code: Code, inputs: &Inputs, limits: &Limits, sink: &mut dyn Write) -> Result<Output, ScriptError> // streamed
has_encode(code: Code) -> Result<bool, ScriptError>
check(code: Code) -> Result<(), ScriptError>        // compile and validate, run nothing
```

`Output` is `Bytes` (buffered), `Streamed(n)` (written to the sink) or `Entries` (named files, when the decoded
result is not an archive container). A run either writes output or adds entries, never both.

Where they run is a process-wide setting (see Isolation): `isolate_with(exe)` sends every call to a jailed script
host child, `set_isolation(Isolation::InProcess)` keeps them in this process, without the jail (for tests). There is
no default: until one is set, every call is refused with `ScriptError::Host`.

`Level`: `sah` (0), `saf` (1), `entry` (2): WebAssembly gets the number, Rhai the name.

## WebAssembly ABI

The module must export `memory` and `decode(level: i32) -> i32`, and may export `encode(level: i32) -> i32`.
Returning 0 means success; any other value is reported as `ScriptError::Failed("decode returned a nonzero code")`
(or `encode`). The number itself is never shown: a script could put key bytes in it.

It may import only these functions, all from the namespace `"studio"`, each with exactly this signature. Any other
import (WASI, `env`, a memory, a global, an unknown name, a wrong signature) makes the module `Invalid`.

`ptr`/`len` are an `i32` address and byte count in the module's memory. A pointer range outside the memory, or a
negative length, traps (`ScriptError::Trap`); it never touches host memory.

| import | signature | meaning |
|---|---|---|
| `archive_len` | `() -> i64` | length of the bytes being decoded |
| `archive_read` | `(offset: i64, ptr, len) -> i32` | reads at `offset`; bytes read (fewer near the end, 0 past it), -1 on a negative offset or host read error |
| `companion_len` | `() -> i64` | length of the paired file (`data.saf` for `data.sah` and back), -1 if none |
| `companion_read` | `(offset: i64, ptr, len) -> i32` | as `archive_read`; -1 if none |
| `input_len` | `() -> i64` | length of the plaintext in `encode`; -1 in `decode` |
| `input_read` | `(offset: i64, ptr, len) -> i32` | as `archive_read`; -1 in `decode` |
| `key_count` | `() -> i32` | number of keys |
| `key_len` | `(i) -> i32` | length of key `i`, -1 if none |
| `key_read` | `(i, ptr, len) -> i32` | copy* key `i` |
| `key_role` | `(i, ptr, len) -> i32` | copy* key `i`'s role (UTF-8) |
| `name` | `(ptr, len) -> i32` | copy* the file name |
| `path` | `(ptr, len) -> i32` | copy* the relative path |
| `entry_present` | `() -> i32` | 1 at entry level, else 0 |
| `entry_offset`, `entry_size`, `entry_index` | `() -> i64` | the entry's numbers; -1 without an entry |
| `entry_name`, `entry_path` | `(ptr, len) -> i32` | copy*; -1 without an entry |
| `entry_field_kind` | `(nptr, nlen) -> i32` | kind of the entry's extra field named at `nptr` (see `param_kind`) |
| `entry_field_read` | `(nptr, nlen, ptr, len) -> i32` | copy* its value |
| `param_kind` | `(nptr, nlen) -> i32` | 0 absent, 1 string, 2 integer, 3 bytes |
| `param_len` | `(nptr, nlen) -> i32` | length of the value's bytes, -1 if absent |
| `param_read` | `(nptr, nlen, ptr, len) -> i32` | copy* the value: UTF-8 for a string, 8-byte little-endian for an integer, raw bytes |
| `output_write` | `(ptr, len) -> i32` | append to the output; returns 0; traps with `OutputTooLarge` past the cap |
| `entry_add` | `(nptr, nlen, ptr, len) -> i32` | add a named entry; returns 0; traps on a bad name or past the caps |
| `primitive` | `(nptr, nlen, key: i32, pptr, plen, offset: i64, ptr, len) -> i32` | run the host's cipher primitive named at `nptr` (see Cipher primitives) on `ptr..ptr+len` in place, with key `key` (-1 for none) and parameters `[bytes at pptr (at most 4096), offset]`; 0, or -1 when refused or it failed (no text) |
| `fail` | `(ptr, len)` | stop with this message (`ScriptError::Failed`; see Errors for what is shown) |

*copy: writes up to `len` bytes at `ptr` and returns the full length (or -1 when there is no such value), so
`len = 0` asks for the length first. Names passed in (`nptr`, `nlen`) are UTF-8, at most 1024 bytes.

Entry names must be relative paths (`/` or `\` between components, at most 1024 bytes) that Windows can create as
written: no empty, `.` or `..` component, no component ending in `.` or a space, none of `<>:"|?*`, no control
characters, no Unicode format characters (category Cf: zero-width marks, direction overrides such as U+202E,
U+FEFF, ...), and no device name (`CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9`, `CONIN$`, `CONOUT$`, in
any case, with or without an extension). A name may not repeat an earlier one, and may not be a file where another
needs a folder (`a` and `a/b`), comparing with `\` as `/` and without case (upper case, then lower, so `ſ`, `ı`,
`ς` and `µ` meet `s`, `i`, `σ` and `μ` as on NTFS; `ß` also meets `ss`, which NTFS keeps apart: refused, not
lost). Each entry charges its name's length x its component count x 4 to the I/O budget. Not checked: 8.3 short
names (`PROGRA~1`), `COM0` and `LPT0`, and components over 255
characters. Writing them safely under an output folder is still the caller's job.

A failed write or entry, a reader that fails (one that reports `Interrupted` is retried up to 8 times in a read,
then fails), and a sink whose final `flush` fails all end the run in both
languages (`Io`); in Rhai they cannot be caught by `try`, so neither a truncated input nor a truncated output
passes for a finished decode. A read past the end is not a failure (it is short or empty), and a negative offset
or an absent input is -1 in WebAssembly and a catchable error in Rhai. Only a refused or failed host primitive is
otherwise an error the script may handle.

A `start` function is allowed and runs on the same fuel; its host calls look at the clock as `decode`'s do (see
Limits). The engine uses eager compilation, `wasmi`'s strict structural limits, no multi-memory and no memory64, and
ignores custom sections (debug info, names).

## Rhai

The script defines `fn decode(level)` and may define `fn encode(level)` (`level` is `"sah"`, `"saf"` or
`"entry"`). Its return value is ignored; it produces data with `output` or `add_entry`. `throw` or a runtime
error ends as `Failed`.

Rhai is built without arrays, blobs, indexing and object maps (`no_index`, `no_object`): a script's values are
numbers, booleans, characters, strings and `Bytes` handles, nothing that holds other values. There is no `.`
method syntax either: call every function in function style, `len(b)`, `xor(b, k)`. A variable passed first is
passed by reference, so `xor(b, k)` changes `b`.

| function | returns |
|---|---|
| `archive_len()`, `companion_len()`, `input_len()` | length, or -1 when that input is absent |
| `archive_bytes(offset, len)`, `companion_bytes(...)`, `input_bytes(...)` | new `Bytes` read from that input (shorter at the end; `input_*` in `encode`); error on a negative argument or an absent input |
| `key_count()`, `key(i)`, `key_role(i)` | the keys (each a `Bytes`) and their roles |
| `name()`, `path()` | the file name and relative path |
| `entry_present()`; `entry_name()`, `entry_path()`; `entry_offset()`, `entry_size()`, `entry_index()` | the entry at entry level; `()` / -1 elsewhere |
| `param(name)`, `entry_field(name)` | a recipe parameter or an entry's extra field: int, string, `Bytes` or `()` |
| `output(b)`, `add_entry(name, b)` (or `emit`), `fail(msg)` | produce output, an entry, or stop |
| `rotl8/rotr8`, `rotl32/rotr32`, `rotl64/rotr64(x, n)` | rotations |

Rhai's own integer, string and character functions do the rest (`sub_string`, `pad`, `to_string`, ...). `import`,
`eval`, `print`, `debug`, `export`, `Fn` and `curry` are disabled (a script using them does not compile), closures
cannot capture variables (`no_closure`), there is no module resolver, no clock (`no_time`), `sleep` and `chars`
throw, and the optimizer is off.

### `Bytes`

A `Bytes` is a handle to a byte buffer, charged to the run's byte budget (see Rhai memory). Copies of a handle
share the buffer; changing a shared one copies it first. A whole `data.sah` level (1.5 MB) fits at the default
limits; a `data.saf` is read and written in pieces. Everything that touches the bytes costs one fuel per byte.

| function | does |
|---|---|
| `bytes(n)`, `bytes(string)`, `from_hex(string)` | new zeroed bytes / a string's UTF-8 / hex digits (spaces skipped) |
| `len(b)`, `is_empty(b)` | length |
| `get(b, i)`, `set(b, i, v)` | one byte (0..=255; out of range is an error) |
| `slice(b, start, len)` | a copy of a part |
| `a + b`, `concat(a, b)` | a new buffer; `a += b`, `append(a, b)` (bytes or one byte) grow `a` in place |
| `reverse(b)` | in place |
| `xor(b, k)` | xor in place with `k` (bytes or one byte) repeated |
| `get_u16_le(b, off)` ... `set_u64_be(b, off, v)` | integers (u64 wraps into Rhai's i64) |
| `apply(b, name, key_index, p1, p2, p3)` | a host cipher primitive in place (0 to 3 parameters); `key_index` -1 for none; parameters are ints, strings or bytes (at most 4096 bytes each); on failure `b` is left empty |
| `output(b)`, `add_entry(name, b)` / `emit(name, b)` | output, or a named entry (no copy until the host stores it) |

An example, run as written by the test `the_documented_entry_decrypt_example_works`: a per-entry decrypt at entry
level, AES-128-CTR through the host, the counter starting at the entry's offset in its `data.saf`, 256 KiB at a time.

<!-- example: entry-decrypt -->
```rhai
fn decode(level) {
    let base = entry_offset();
    let at = 0;
    while at < archive_len() {
        let piece = archive_bytes(at, 262144);
        apply(piece, "aes-128-ctr", 0, param("iv"), base + at);
        output(piece);
        at += len(piece);
    }
}
```

### Cipher primitives

The host may pass `Inputs::primitives: Option<&dyn Primitives>` (default `None`), whose
`apply(name, key, params, data) -> Result<(), String>` transforms `data` in place: AES, ChaCha or whatever the
host offers, so this crate holds no cipher. The script names a key by index; the host passes that key's bytes. The
host charges its I/O budget one per byte (and Rhai fuel one per byte). A refusal (no primitives, no such key, a
parameter too long) or the primitive's error is a catchable error in Rhai and -1 in WebAssembly; its text reaches
the user under the same rule as the script's own text (see Errors), so it is never shown when the run has keys.

## Scripts in a sah-recipe, by target

A recipe's `script` layer runs at every target (`studio-formats`, `script_layer.rs`); the studio turns scripts on
per recipe. What the script sees:

| | `sah` (data.sah) | `entry` (each data.saf entry) | `saf` (the whole data.saf) |
|---|---|---|---|
| `archive` in `decode` | the layer's bytes | the entry's stored bytes (its layer's) | the whole data.saf's bytes (the layer's), read from any offset |
| `archive` in `encode` | the bytes the layer held when the file was opened (empty for a new file): its header, trailer or IV to write back | the same, for the entry | empty: data.saf is written anew |
| `input` in `encode` | the plain bytes | the entry's plain bytes | all of data.saf's new plain bytes |
| `companion` | none | the client's data.sah as stored (a save seals an entry with the one stored when it began) | the client's data.sah as stored (a save writes data.saf anew with the new one) |
| output | buffered, at most 32 MiB | buffered, at most 32 MiB | streamed, any length: the layer's plain bytes may be longer or shorter than its stored bytes |
| entry | none | `entry_*`, and the extra fields `time` (the index's field after the size, when known) and `relative_path` (the path without the root folder) | none |

Over the whole data.saf the script runs once when data.saf opens: its output is kept in a temporary file, encrypted
under a key made for that file alone (no plain byte reaches the disk), and every read is served from it. A save
writes data.saf anew: the new plain bytes are kept the same way, and the script's `encode` runs once over all of
them at the save's end, its output streamed into the new data.saf; the save reads it back before it replaces the old
one. Its fuel is the default plus 64 a byte and its time the open's plus a second a 16 MiB, so a script over gigabytes
is bounded by their size.

**Random bytes.** In `encode` the primitive `random` fills its bytes from a ChaCha20 stream seeded once a run from
the system's random source (a new IV, salt or nonce for each save): `apply(b, "random", -1)` in Rhai, `primitive`
with the name `random` and key -1 in WebAssembly. `decode` has none (refused): what a file reads as may not depend
on chance.

Worked examples (each run as written by a test in `studio-formats`, `edit_verify_tests.rs`):

<!-- example: header-script -->
```rhai
// A 4-byte header before the bytes, which are xored with it: written back as read, or drawn for a new file.
fn decode(level) {
    let h = archive_bytes(0, 4);
    let b = archive_bytes(4, archive_len() - 4);
    xor(b, h);
    output(b);
}
fn encode(level) {
    let h = bytes(4);
    if archive_len() >= 4 { h = archive_bytes(0, 4); } else { apply(h, "random", -1); }
    let b = input_bytes(0, input_len());
    xor(b, h);
    output(h + b);
}
```

At `saf` the same script runs over the whole data.saf (`a_whole_data_saf_script_reads_and_saves_through_its_length_change`):
its archive is empty in `encode`, so each save draws a new header. At `sah` (`a_data_sah_script_writes_back_its_header_or_draws_one`)
the header read is written back.

<!-- example: entry-metadata -->
```rhai
// The entry's path without the root folder, its time, number and stored size before its bytes.
fn decode(level) {
    let p = bytes(entry_field("relative_path"));
    append(p, entry_field("time"));
    append(p, entry_index());
    append(p, entry_size());
    output(p + archive_bytes(0, archive_len()));
}
```

(`an_entry_script_reads_its_entry_metadata`.)

## Limits (`Limits`, defaults)

| limit | default | applies to |
|---|---|---|
| `fuel` | 4,000,000,000 (about 1 to 6 s, see below) | WebAssembly fuel (`memory.copy`/`fill`/`init` and `table.*` one per 8 bytes), plus 1,000 per host call (5,000 for one that reads a name or calls a primitive) and one per 8 bytes it moves; Rhai: 100 per operation, 20,000 per round trip to the host (reads, output, entries, primitives), 500 per host string, plus 1 per byte a `Bytes` function touches |
| I/O budget | `fuel * 8` bytes | bytes the host reads, writes or stores for the script (both languages) |
| `max_memory` | 256 MiB | WebAssembly memory (and table elements / 64, 8 bytes each); all Rhai values together (see Rhai memory) |
| `max_output` | 4 GiB | output streamed to a sink |
| `max_buffered` | 64 MiB | output held in memory, plus each entry's bytes, its name twice and 128 bytes |
| `max_entries` | 65,536 | entries |
| `rhai_backstop` | 30 s | a wall-clock backstop for both languages (see below); the name is kept for compatibility |
| module size | 16 MiB | refused before parsing |
| module code | 512 Ki operator units (code, constant expressions and element items together; an operator that moves values weighs one more per value), 2 MiB of code, 8 MiB outside custom sections, 1 Mi locals, 16 operators per constant expression, 64 Ki element items per segment and 256 Ki in all, nesting 4096, 10,000 items per section, plain function types of at most 32 parameters and 4 results, blocks of at most 4 parameters | refused before compiling (see WebAssembly compile memory) |
| Rhai source | 1 MiB | refused before compiling |
| Rhai depth | 8 calls, 32 expression levels (about 15 nested calls or operators) | a deeper script does not compile or traps |
| Rhai variables | 32 per call frame (parameters included) | more traps |
| Rhai call arguments | 16 per call | more does not compile (`Invalid`): Rhai's search for a function grows with the count (28,000 arguments took 19 s for about 100 fuel) |
| Rhai string | `string_cap`: 2048 bytes per value at the default `max_memory`, less for a small limit (see Rhai memory) | longer is `OutOfMemory` |
| Rhai `Bytes` | all buffers together: `max_memory * 3/4` (192 MiB by default), each buffer's capacity plus 128 bytes | more is `OutOfMemory` |

Measured (release build, one core, default limits; the machine was shared, so times vary by up to 3x between runs):

| run | fuel | time |
|---|---|---|
| a 1 MiB xor in WebAssembly | 24 M | 6.3 ms |
| a 1 MiB xor in Rhai with `xor`, 64 KiB pieces | 2.9 M | 3.5 ms |
| a 1 MiB xor in Rhai byte by byte (`get`/`set`), 16 KiB pieces | 1.9 G | 471 ms |
| WebAssembly endless loop | all | `OutOfFuel` after 3.0 to 6 s (1.5 ns a unit) |
| WebAssembly loops of 64 MiB `memory.fill` / `memory.copy`, `table.fill` / `table.copy` | 400 M | 1.0 to 1.5 / 0.6 ns a unit (5 to 7 ns before bulk operations were charged one per 8 bytes) |
| WebAssembly loop of a 20 ms host primitive, in `decode` / in `start`, 1 s backstop | few | stops 5 / 9 ms past the backstop (40 / 20 s before) |
| WebAssembly loop of `key_count` / `archive_read` (0 bytes) / `key_len` / `param_kind` | all | `OutOfFuel` after 0.08 to 0.25 s each over two runs (42 / 44 / 332 s before host calls were charged) |
| Rhai `loop { }` | all | `OutOfFuel` after 0.1 s |
| Rhai `loop { n += 1; }` | all | `OutOfFuel` after 0.7 to 1.7 s (22 s at the old 20 fuel an operation) |
| Rhai loop of `archive_bytes(0, 0)` / `apply` / `key_role` | all | `OutOfFuel` after 0.16 to 0.76 / 0.17 to 0.51 / 0.9 to 2.5 s |

Fuel is deterministic and every host call is charged, so fuel tracks time within a few times either way. Both
languages also stop at `rhai_backstop` of wall time as a safety net: Rhai reads the clock every 16 operations;
WebAssembly runs in slices of 10 M fuel and the host reads the clock between them, and in every host call that
moves 64 KiB or more and every primitive call, whose time is the host's (a `start` function runs as one slice, so
between its host calls only fuel bounds it). Neither exposes the clock to the script.

### WebAssembly compile memory

`wasmi` compiles the whole module before it runs, outside `max_memory` and the backstop, and keeps a record of
every operator it reads, every element item and every section item; an operator that moves values (a branch to a
block with results) also emits a copy per value. So before compiling, the host reads the module once (`wasmparser`:
bounded reads, errors and no panics on malformed input) and counts, across the whole module (repeated sections
included):

- operator units, at most 512 Ki (`MAX_OPERATORS`): one per operator of every function body and constant
  expression (global, table, element and data offsets, element items) and per element item, plus one per value the
  operator moves: `br`, `br_if`, `else`, `end` and `return` the results of their target (a loop's parameters), a
  call or `call_indirect` its parameters and results, `br_table` its target's results once per target, a block its
  parameters. The scan keeps the stack of open blocks and resolves each block type through the type section;
- types: plain function types (no recursion groups) of at most 32 parameters and 4 results (`MAX_RESULTS`;
  compilers use 0 or 1), and blocks of at most 4 parameters, checked on the raw bytes;
- locals: at most 1 Mi declared by all functions together (`MAX_LOCALS`);
- at most 16 operators in one constant expression (`MAX_CONST_OPERATORS`; compilers emit 2), and the
  extended-const proposal is off, so a constant expression is one constant or `global.get`;
- element items: at most 64 Ki per segment and 256 Ki in all;
- bytes: at most 2 MiB of code (`MAX_CODE_BYTES`) and 8 MiB in all sections but custom ones (`MAX_LOADED_BYTES`);
  custom sections (debug info, names) are skipped, within the 16 MiB file cap;
- nesting of `block`/`loop`/`if`: at most 4096 per function; items: at most 10,000 per section.

`wasmi`'s strict limits cap the rest (10,000 functions, 1,000 globals, 1,000 segments).

**Bound: compiling a module takes at most 64 MiB of host memory and well under a second.** In the studio this scan
is the fast first filter; the script host's job (see Isolation) is the hard bound, should a module the scan passes
compile larger. Measured worst: 32 MiB
for operators at the cap (`br_if` to a block of one result), plus about 3 x the other bytes (export names, the
costliest); 53 MiB together. The longest compile measured is 0.2 s (release build), bounded by the operator, locals
and byte caps.

Measured with a counting allocator (release build; peak heap of `check` above the state before it; "at the cap" is
the largest accepted size, the worst of 16 sizes up to it):

| module | before the caps | now |
|---|---|---|
| fixture `real-module`, release: 65 KiB, 53 KiB code, 26,890 units, nesting 58, 17 items | 0.3 MiB | 0.3 MiB, 23 ms (margins: 19 x units, 38 x code) |
| fixture, unoptimised with debug info: 4.1 MiB, 165 KiB code, 75,432 units, nesting 35, 29 items | 0.7 MiB | 0.7 MiB, 19 ms (margins: 7 x units, 12 x code) |
| 1 MiB: a block of 32 results, then 261,000 `local.get; br_if 0` (the stress case) | 407 MiB | refused (results) |
| the same with 16 / 8 results / 1 result | 216 / 118 / 44 MiB | refused (results / results / units) |
| 32-parameter, 32-result calls | | refused (results) |
| `br_if` to a block of 1 / 4 results, at the cap | | 32 / 24 MiB |
| `br_table` of 16 targets to a block of 4 results, at the cap | | 24 MiB |
| `return` of 4 results in `if`, at the cap | | 18.5 MiB |
| `if`/`else` of 4 results / `br` out of a block of 4, at the cap | | 10.5 / 7.4 MiB |
| calls `() -> 4 results` / of 32 parameters and 4 results, at the cap | | 3.3 / 7.5 MiB |
| `br_table` of 1000 targets (4 results / none), repeated to the cap | | 0.1 / 0.3 MiB |
| `if` / `if`/`else` / `return` in `if`, at the cap | 56 / 91 / 43 MiB (1.8 MiB of code) | 27 / 26 / 20 MiB |
| calls `() -> ()`, at the cap | | 28 MiB |
| loops with `br_if` / `memory.size`, at the cap | 32 MiB | 14 / 12 MiB |
| `br_if` to one result at the cap, plus 10,000 exports with 700-byte names (7.4 MiB) | | 53 MiB, the worst |
| 10,000 functions x 29,000 locals | 1.8 MiB, 0.9 s | refused (locals) |
| 9,999 functions x 104 locals (1.04 Mi) | | 1.5 MiB, 22 ms |
| a global of 5.2 M `i32.const; i32.add` pairs (14.9 MiB) | 256 MiB | refused |
| element or data offsets of 5 M pairs (14.3 MiB) | 256 MiB | refused |
| 1000 data offsets of 1700 pairs (4.9 MiB) | 52 MiB | refused |
| 5 M / 1 M passive `ref.func` or `ref.null` items | 114 / 23 MiB | refused |
| 1000 segments of 4000 `ref.func` items | 92 MiB | refused |
| a recursion group of 1 M types | 61 MiB | refused |
| 10,000 imports or exports with 800-byte names (7.7 MiB) | | 25 to 27 MiB (then refused: imports, no `memory`) |
| 1000 data segments of 7000 bytes | | 6.9 MiB |
| a 15 MiB custom section | 0 | 0 |

### WebAssembly memory at run time

Besides its linear memory (`max_memory`), a running module holds: its table, at most `max_memory / 64` elements of
8 bytes (32 MiB at the default); `wasmi`'s value stack, at most 1 M slots of 8 bytes (8 MiB) with calls at most
1000 deep; and the compiled `Module`, kept for the run, at most the compile bound above. So a WebAssembly run uses at
most about `max_memory * 9/8 + 72 MiB` of host memory, plus `max_buffered`.

### Rhai memory

A Rhai value is a number, a boolean, a character, a string, a `Bytes` handle, or a fixed-size value (a range).
None holds other values, so Rhai's per-value size check (made on the value an operation changes) covers each one,
and the total is the sum of two parts, each bounded:

- **`Bytes` buffers**: every buffer is charged to one byte budget of `max_memory - max_memory / 4` before it is
  allocated: its capacity plus `BUFFER_OVERHEAD` = 128 bytes for the two small allocations that hold it (about 72).
  Growth allocates a new buffer charged in full while the old one is still held, so the copy in between is inside
  the budget; a copy made because a shared buffer changes is charged the same way; a read is charged before the
  host allocates it. The bytes come back when the last handle drops. Output and entries pass the buffer to the
  host without a copy; what the host keeps is `max_buffered`, as before.
- **Everything else**: at most `live_values(P)` values at once, 9 frames (8 calls and the top level) x (32 variables
  + P + 1) + 1 in flight, where `P` is read from the compiled script: the most values one function body keeps
  waiting while it works out another (each call or operator holds the operands already worked out, a string
  literal what it has built, a `for` or `switch` what it walks). One value costs at most 3 x its string bytes
  (spare capacity, and the old buffer while it grows) + `VALUE_HEADER` = 64 bytes. The string cap is
  `string_cap = (max_memory / 4 / live_values(P) - 64) / 3`, at most 2048; a script for which it would fall under 64
  bytes is refused as `Invalid`. Rhai's own string functions whose result can outgrow their input (`replace`,
  `pad`, `to_upper`/`to_lower`, `make_upper`/`make_lower`) are replaced by versions that check the result's size
  before building it; `to_debug` of a string is refused. A host string (`param`, `entry_field`, `name`, `path`,
  `key_role`, `entry_name`, `entry_path`) longer than the cap is refused before it is copied, and a parameter or
  field string longer than 2048 bytes is not copied for the script at all.

Total for the script's values: at most `max_memory`; at the default 256 MiB, `Bytes` 192 MiB and the rest 64 MiB
(of which ordinary code, `P` = 2 and `live_values` 316, can use 316 x (3 x 2048 + 64) = 1.9 MiB). At 1 MiB:
`Bytes` 768 KiB, the rest 256 KiB, a string cap of 255 bytes for `P` = 2. Outside the bound:
the compiled script (from at most 1 MiB of source), the engine's fixed state, and what the host keeps
(`max_buffered`).

Measured with a counting allocator (release build; peak heap during the run above the state before it):

| script | 16 MiB | 256 MiB |
|---|---|---|
| doubling one buffer (`b += b`) | 8.0 MiB, `OutOfMemory` | 125 MiB, `OutOfMemory` |
| appending 1 MB pieces | 11.6 MiB, `OutOfMemory` | 184 MiB, `OutOfMemory` |
| changing shared handles (copies) | 0.2 MiB, `OutOfMemory` | 191 MiB, `OutOfMemory` |
| `+` of large buffers | 0.2 MiB, `OutOfMemory` | 191 MiB, `OutOfMemory` |
| buffers held down 8 calls | 9.7 MiB, `OutOfMemory` | 167 MiB, `OutOfFuel` |
| join and xor in a loop | 11.6 MiB, `OutOfMemory` | 99 MiB, `OutOfFuel` |
| strings doubled at every level, 8 calls deep | 0.2 MiB, `OutOfMemory` | 0.2 MiB, `OutOfMemory` |
| 3000 string arguments in one call | refused (`Invalid`) | 0.8 MiB, `OutOfMemory` |

And at `max_memory` = 1 MiB (same probe; the base is about 170 KiB of engine state):

| script | 1 MiB | 256 MiB |
|---|---|---|
| doubling one buffer | 687 KiB, `OutOfMemory` | 128 MiB, `OutOfMemory` |
| appending 10 KB pieces | 942 KiB, `OutOfMemory` | 192 MiB, `OutOfMemory` |
| copies of a shared 200 KB buffer | 761 KiB, `OutOfMemory` | 1.1 MiB, done |
| 768 KiB of `Bytes`, then 28 strings at the cap in each of 8 frames | 951 KiB, `OutOfMemory` | 1.3 MiB, done |
| 30 variables of 1000 bytes in each of 7 frames | 181 KiB, `OutOfMemory` | 189 KiB, done |
| `replace` of 1024 `a` by 1024 `b` | 176 KiB, `OutOfMemory` | 179 KiB, `OutOfMemory` |
| `pad` with a 4-byte character | 174 KiB, `OutOfMemory` | 174 KiB, `OutOfMemory` |
| five reads of a 20 MiB string parameter | 177 KiB, `OutOfMemory` | 177 KiB, `OutOfMemory` |

## Isolation

The caps above are checked by the sandbox in the process that runs it. The studio and `sah-recipe` do not trust
them alone: at start they call `isolate_with(current_exe)`, and every `decode`, `encode`, `check` and `has_encode`
then runs in a child process, the same exe started with `--script-host` (its `main` calls `host_main()` before
anything else starts). The child runs the request with the same in-process sandbox, inside:

- a **Windows Job Object** (crate `studio-jail`): the child dies with the job (closing the studio's handle kills
  it), dies on an unhandled exception instead of showing a dialog, may start no process, gets no UI rights, and may
  commit at most `2 x max_memory + max_buffered + 64 MiB (COMPILE_HEADROOM) + 16 MiB (HOST_BASELINE)` (twice the
  memory, as a primitive's bytes are copied out of it and back), set again before every request;
- an **AppContainer with no capabilities** (profile `DataStudio.ScriptHost`): no network (loopback included),
  no file of the user's; it reads System32 and its own exe. The studio grants the profile read and execute on the
  exe once: it reads the exe's access list and writes only when the rule is missing, skips an exe under Program
  Files (every AppContainer already reads there), and refuses an exe with no access list at all (a list holding
  only the profile's rule would lock its owner out). The environment holds only `SystemRoot` and `LOCALAPPDATA`
  (Windows refuses to start an AppContainer process without it, `ERROR_ENVVAR_NOT_FOUND`; it only needs it set, so
  it is the fixed `C:\ProgramData\StudioJail`, which names no user); the working folder is System32. It inherits
  exactly its three pipe ends, made inheritable only under a process-wide spawn lock;
- **process mitigations**: images load only from local files that are not low-integrity (`IMAGE_LOAD_NO_REMOTE`,
  `NO_LOW_LABEL`), and the child process policy forbids starting any process (besides the job's limit of one). The
  child is started detached from any console (`DETACHED_PROCESS`): with a console Windows would start a console
  host for it, which that policy forbids.

It is created suspended, already in its job and container, and then resumed. The child holds no file: it asks the
studio for every read of the archive, companion and input (256 KiB windows, at most 4 MiB a frame), for every cipher
primitive, and sends its output. The studio runs each read and primitive call through a sandbox session of its own
(charged against the run's I/O budget, a primitive's parameters and key index checked, its error worded as
in-process; a primitive runs on the studio's own copy of the key the script named by index), and feeds the output
through it too, so every budget, output cap and entry-name check holds whatever the child sends.

The child does receive the run's keys: the script reads them (`key`, `key_read`), so it must. `Inputs.keys` holds
only the roles the caller gives the script (the recipe layer passes only the roles that layer lists), and a run
with none sends none. Every error text the child sends back is the child's word: in a keyed run it is withheld
whole, whatever its kind (see Errors).

Bounds, and what the user reads when they break:

| bound | where | error |
|---|---|---|
| fuel, `max_memory`, `max_buffered`, ... | the sandbox in the child, first | as in-process (`OutOfFuel`, `OutOfMemory`, ...) |
| the module scan | the child, before compiling: a fast first filter | `Invalid` |
| the job's memory cap | Windows; the child's allocator aborts | `Host("the script used more than its memory limit")` |
| wall clock: `rhai_backstop` + 5 s (`DEADLINE_MARGIN`) | the studio ends the job | `Host("the script ran past its time limit")` |
| anything else (a crash, a garbled answer) | the studio ends the job | `Host("the script host stopped unexpectedly")` |
| the child cannot start (no profile, exe unreadable, ...) | the studio | `Host("the script host could not start: ...")`, never a silent run in-process |

The job's CPU-time limit is not used: Windows checks it only every few seconds, so fuel and the wall-clock deadline
are the time bounds. After a breach the child is gone; the next request starts a new one.

**Protocol.** Length-prefixed frames over the child's stdin and stdout (a 4-byte little-endian length, a tag, the
fields); every length is checked against a cap before anything is allocated. A request is at most 64 MiB, refused
by the studio before it is sent. The studio reads a child's frame's tag before its body and caps it by the tag: a
read request 32 bytes, a write or output frame 4 MiB + 16, a primitive call `max_memory` + 64 KiB (each of its byte
parameters at most 4096, checked before it is copied; the call runs in place in the frame), an entry `max_buffered`
+ 64 KiB, the end 64 KiB; any other tag ends the child. A read returns at most 4 MiB. When the studio ends a child
its pending read or write is cancelled, so a pipe end held open elsewhere cannot hang it. The child
first says hello with a magic and the protocol version, and every request repeats the version: a studio and a child
from different builds (an updater swapped the exe) refuse each other cleanly. The child zeroes keys, byte, string
and entry parameters, and every frame once a request is done.

**One child per operation.** `host_scope()` returns a guard: while it is held, the runs of this thread share one
child; without one, each run starts its own. Measured (release, this machine, shared with other builds):

| | cost |
|---|---|
| start a child and run a tiny Rhai script | 25.7 ms (median of 20) |
| the same request to a warm child | 0.60 ms (in-process 0.47 ms) |
| 2 MB Rhai xor (`xor`, 64 KiB pieces) | child 9.2 ms, in-process 5.6 ms |
| the `real-module` fixture, 4 MiB stored (AES-128-CTR, inflate) | child 277 ms, in-process 278 ms |
| the child's committed memory after one tiny request / after the 4 MiB module run | 1.2 MiB / 21 MiB |

The uninstaller removes the profile: the NSIS hook runs `"<exe>" --script-host-cleanup` (`cleanup()`, exit 0 always).
AppContainer profiles are per user: a per-machine uninstall removes only the uninstalling user's profile, and the
MSI installer has no hook, so it leaves the profile in place. A left profile is inert (a name, a SID and an empty
folder under the user's `AppData\Local\Packages`) and is reused if the studio is installed again.

Not used, so not limits the child has: a less privileged AppContainer (LPAC, which would need the exe and every
DLL it loads granted to `ALL RESTRICTED APPLICATION PACKAGES`) and the win32k lockdown policy (the Rust runtime and
`std` load `user32` indirectly through some system DLLs; untested). The job's UI restrictions still apply.

## Errors

`ScriptError` is `OutOfFuel`, `OutOfMemory`, `OutputTooLarge`, `Trap(msg)`, `Invalid(msg)`, `Failed(msg)`,
`Io(msg)` (the host's reader or sink failed) or `Host(msg)` (the isolated script host: see Isolation).

Text the script wrote or chose (its `fail` message, a thrown value, a Rhai runtime error, which quotes names, indexes
and values the script picked, a WebAssembly trap other than the engine's fixed trap kinds, an entry name in an
error) is handled by one rule:

- When the run's `Inputs` hold anything that may be secret (a non-empty key, any non-empty parameter of any kind,
  or any entry field), none of it is shown: the message is the fixed
  `"the script reported a failure"`, and an entry name is left out of its error. A script can encode a key in any
  way (decimal, base64, a length, an index), so no filter could catch it.
- Isolated (see Isolation), a keyed run's error text from the child is withheld whole whatever its kind, the
  host's own messages included: the studio cannot tell them from the script's. Without keys the child's text is
  cut to 1024 characters and its control characters blanked.
- Without keys, the text is cut to 200 characters first, then its control characters are blanked. A thrown value
  is formatted only up to that length.

This covers error text only. The decoded output is the script's to choose: `output(key(0))` (or `key_read` then
`output_write`) puts key bytes in the output, by design, as any decoder that uses a key could. Treat a script
like the key it is given.

A WebAssembly result code is never shown (see above). Messages the host writes (out of fuel, the backstop, called
too deep, both output and entries, ...) are shown as they are.
