# Encrypted `data.sah` and `data.saf`: keys, detection and recipes

Some servers encrypt their client's `data.sah`, and sometimes its `data.saf`, with a cipher and a key of their own.
The studio opens such a client when it has the key, and writes it back encrypted the same way. It promises one thing:
**a file whose method is known and whose secrets are given opens, and nothing that was not verified is shown as
verified.**

Code: `crates/studio-sah/src/sah/encryption/`:

- `mod.rs` opening and the stated layouts, `recipe*.rs` one cipher layout (`Recipe`);
- `doc.rs` recipe files (`RecipeDoc`), `doc_check.rs` their checks, `doc_verify.rs` labels and key checks;
- `layers*.rs` the layers, `steps*.rs` key steps and byte sources, `saf.rs` and `saf_chunk.rs` data.saf recipes;
- `script_layer.rs` the script layer (run by `crates/studio-script`, jailed by `crates/studio-jail`);
- `detect/` the search, `help.rs` the help for a file nothing opens;
- `schema.rs` the schema's mirrors of `studio_crypt` types. `docs/sah-recipe.schema.json` is generated from these
  types and is the authority on field names and shapes; this page says what they mean.

The Keys dialog is `src/features/legacy/SahKeys.tsx` and `SahRecipes.tsx`; the preferences commands are
`src-tauri/src/commands/prefs.rs`.

## How a data.sah is opened

In this order; the first that gives an index that reads is taken.

1. **Plain or scrambled.** An index that starts with `SAH`, or one whose counts are scrambled. A file that starts with
   `SAH` but does not read is tried only with recipe files (a format may leave its header plain), never searched.
2. **Recipe files.** Each key that carries a recipe (a library recipe, a key profile), with the key files bound to its
   roles; 25 s for all of them. A recipe for a data.saf or its entries is not tried here.
3. **Stated layouts, then the old AES search.** A key file whose layout was stated under *Layoutâ€¦* is tried with that
   layout only. The others are tried under every AES layout the old search knows, cheapest first (25 s for all keys).
4. **The structured search.** Key files with no stated layout or recipe, over the declared space (below), within the
   quick budget. A recipe it finds is opened as a recipe file is.

When the client's `data.saf` is known, an encrypted index is taken only when every file it names lies within it. If a
recipe the owner gave was tried and failed, its reason is the error shown.

**Writing back.** A save writes the index under the same recipe and key, with a new IV or nonce (and new salts where
the recipe does not pin them). Every save is opened again with the same key before it is written; one that would not
read back to the same bytes is never written. A recipe that cannot be applied in reverse (a script with no `encode`)
opens the client read only, and says which layer.

## data.saf

A recipe's `target` says what it opens:

| `target` | Opens | How |
|---|---|---|
| `sah` (default) | the data.sah | the whole file in memory |
| `saf` | the whole data.saf | in pieces of at most 1 MiB where its layers run from any byte, else in memory or through a script |
| `entry` | each entry of the data.saf | the entry's stored bytes, whole, one entry at a time |

A client may have one of each: the first key with a recipe for the whole data.saf and the first with one for its
entries are taken, and an entry recipe then runs within the whole-file one.

- **Offsets are of the plain bytes.** The index's offsets and sizes count in the whole data.saf's plain bytes: after a
  `saf` recipe's cipher header, and before any `entry` recipe. An `entry` recipe gets the entry's `offset` and `size`
  as the index gives them (the bytes data.saf stores for it).
- **What runs from any byte of a whole data.saf.** CTR, the stream ciphers (RC4, OFB, PCBC and IGE from states kept
  every 1 MiB), ECB, CBC, CFB, XTS, xor, the bytewise ciphers, a `partial` layer of `first`, `from` (from the start) or
  `every` ranges, padded and trailer ciphers, an AEAD with one tag as the outermost layer, and AEAD in chunks as the
  innermost layer (its chunk size stated, its tags not at the end). Its key may read only its cipher's header and
  trailer. At most 8 layers, groups opened. A `saf` recipe has no `fingerprint`.
- **What runs over all of it at once, in memory.** Every other layer (codecs, frames, `minSize`, `tail`, ciphertext
  stealing, armor, reversal, shuffles, other chunk layouts, size fields, MACs): at most 64 MiB stored and 32 MiB plain,
  and a larger data.saf is refused with the limit. State those in an `entry` recipe for a larger one.
- **Scripts over a whole data.saf** stream through an encrypted temporary file. What one may write is limited to 8 times
  what it reads and 32 MiB more, at most 16 GiB, and when data.saf is opened by the free space of the disk of the
  temporary folder, less 256 MiB; past that it is stopped, and told which of them it was.
- **Saves append** where every layer runs from any byte and has no padding, trailer or chained state: new bytes go after
  the last; a whole-block cipher's last block is zero-filled; a chunk is sealed once, when full or at the save's end. A
  CBC or CFB save re-encrypts from the first changed block to the end, in pieces. Any other recipe's save writes
  data.saf anew.
- **Saves that write data.saf anew** (a padded cipher, a trailer, a script over it) write `data.saf.new` (or a `.new`
  beside each part) and `data.sah.new`, read them back, then put them in place together under a save journal,
  `data.saf.reseal`: text with a version line, each new file's SHA-256, length and name, their count, and a SHA-256 over
  all of it. A save stopped there is finished by the next open (or save), which keeps each original it finds as
  `<file>.replaced` (`-2` on when that name is taken); delete them once the client opens as it should.
- **A journal that does not check is never followed.** It may name only this client's data.saf (or every one of its
  numbered parts) and data.sah, and every file it names must hold the bytes it states, as `.new` or in place; a link is
  refused. Otherwise nothing is changed, and the client does not open or save until you act: if no save was
  interrupted, move `data.saf.reseal` away and open it again; else restore data.saf and data.sah from a backup. Copies
  from an interrupted save may lie beside them as `<name>.new`, `<name>.replaced`, or `<name>.old` from an older build:
  do not delete those until the client opens. The bare list of names that builds before 2026-12-15 wrote is refused too.
- **A save needs a proven key.** A cipher with no tag opens under any key, to garbage. Before it writes, a save reads
  the client's files and asks them to show that the key is right: a tag, an HMAC or a key check of 4 bytes or more
  checked under it, or plain bytes far from evenly spread where the stored ones are not (text, tables, textures). A
  layer that moves bytes or changes each alike (a keyed shuffle, a one-byte xor) is shown by media files (dds, png, ogg,
  wav) of at least 8 sizes opening to their first bytes. Otherwise the save is refused ("the key is not confirmed") and
  nothing is written; the client still opens to read. A recipe without a key and a client with no files need no proof.
  Where a script that takes no key runs after the keyed layers, or over an entry before them, only a tag or a key check
  is proof. To compare, a save reads at most 1 GiB again, and no evenly spread bytes. A codec's own check (zlib, gzip, xz,
  bzip2) after the ciphers is no proof where such a script runs before it, or after it when the codec has a size field.
- **An index with only its offsets and sizes masked** reads as a plain one whose data.saf was cut short. It opens by a
  recipe that puts every file inside data.saf, none over part of another. It is saved only when the recipe's own tag
  checks, or when a file whose numbers the recipe changed shows its place: it ends where the next file or data.saf does,
  and its `entry` recipe's tag or key check passes, or it is a media file that starts with its format's first bytes
  (the first 64 such files are tried, and none may start otherwise). Else it opens read only.
- **Entry size.** An `entry` recipe opens entries of at most 32 MiB plain and 64 MiB stored.
- **Labels.** AEAD in chunks gives `verifiedChunks`. One tag over the whole data.saf is checked when it opens, and a
  wrong one refuses it. Nothing else over a whole data.saf checks its bytes.
- Only an `entry` recipe may read the entry's name, path, offset, size or number (`entryName` and on).

## What the search finds by itself

The structured search (`detect/`) runs over the declared common space, `detect/space.json`: data, not code. Nothing in
it knows one server's format.

1. Each reading of each key file (`0x..` lists, hex, base64, text, raw) and each derivation the space lists (as is,
   digests, HKDF, EVP, PBKDF2, scrypt, Argon2id), cheapest tier first.
2. Under each derived key, every cipher (AES, Camellia, ARIA, Twofish, Serpent, SM4, SEED, Blowfish, 3DES, ChaCha20,
   XChaCha20, Salsa20, RC4), mode, IV or nonce source and data start, tested on the first plain bytes only: do they
   start an index, or a zlib, deflate, gzip, zstd or LZ4 frame stream that starts one?
3. Each hit grown into whole recipes (trailer, tag, padding, additional data, chunks, size field), each opened by the
   engine. A recipe is found only when the engine opens the file and the index reads whole. A magic alone never
   verifies.
4. None found: a ranked shortlist of up to 12 near misses, each with what passed and what failed.

A quick search gives up after 25 s (all keys together; a debug build gets less in the app). A deep search (`deep` in
the CLI) tries every tier and data start for 30 minutes at a time, and saves its place to resume.

Speed (release build, 16 threads, the same generated cases before and after the 0.1.2 work): a deep search's scan costs
about 270 ms of thread time per unit (a key derivation under one pass of modes), from about 800 ms; deep searches that
found their recipe took 35.7 s instead of 101.4 s, 86 s instead of 200 s, 56 s instead of 148 s. The rest is block
cipher calls the space needs once per IV source, nonce step and data start (GCM-SIV, OCB, IGE and CFB-8 most). An IV,
nonce or tag near the end is tried only within the declared trailer plus the mode's tag and nonce of the end. `search`
and `deep` take `--profile` (where the time went) and `--threads N`; `deep` takes `--max-units N` (a fixed slice).

The old AES search (`detect/aes.rs`, rung 3) stays: AES keys as they are, SHA-256, HKDF-SHA256 and PBKDF2-SHA256 with
salts from the first 256 bytes, every IV or nonce the file could hold, chunks of each power of two.

A layout outside these needs a recipe file, or a layout stated under *Layoutâ€¦*.

## Recipe files

A recipe file is versioned JSON (`"format": "sah-recipe"`, `"version": 1`). It holds no key, only the names of the
roles that key files fill:

```json
{
  "format": "sah-recipe",
  "version": 1,
  "name": "Example server",
  "about": "AES-256-CTR under SHA-256 of a passphrase, then zstd",
  "roles": [{ "name": "pass", "form": { "kind": "text" } }],
  "layers": [
    { "kind": "cipher",
      "recipe": { "mode": "ctr", "kdf": { "kind": "raw" }, "header": 16,
                  "iv": { "kind": "at", "pos": { "at": 0 } } },
      "key": [ { "step": "bytes", "bytes": { "from": "role", "role": "pass" } },
               { "step": "hash", "hash": "sha256" } ] },
    { "kind": "codec", "codec": { "codec": "zstd" } }
  ]
}
```

| Field | |
|---|---|
| `format`, `version` | `"sah-recipe"` and `1`; anything else is refused |
| `name`, `about` | text, shown with it |
| `roles` | the secrets it takes ([Roles](#roles-and-key-forms)); none means one, `key` |
| `params` | named texts its steps read (`{"name", "value", "about"}`), changed without touching the layers |
| `target` | `sah`, `saf` or `entry` ([data.saf](#datasaf)) |
| `verify` | `parse` (default): the plain bytes reading whole verify it; `tag`: a tag or HMAC over all of it must check, else it opens read only; `none`: nothing does, it is shown unverified |
| `fingerprint` | a key check the file stores ([Fingerprint](#fingerprint-key-check)) |
| `layers` | the layers, outermost first; written back innermost first |

Unknown fields are refused everywhere, and errors quote nothing of the file. On import, notes warn of a literal of
8 bytes or more fed into a key (it is exported in clear: bind it to a role), a recipe that exposes its keys, a fixed
nonce, and a key check with no slow derivation in front.

### Places in the bytes

- **`Pos`** `{"at": n}` is `n` bytes from the start, `{"at": n, "fromEnd": true}` `n` bytes before the end.
- **`Span`** `{"pos", "len"}` is `len` bytes at `pos` (a salt). **`Range`** `{"from", "to"}` is `from` up to `to`.
- They count in the bytes the layer is given: for the first layer the file, for an inner one what the layer outside
  it opened to. At most 64 KiB from an end.

### Layers

`kind` names each. `aes` and `stream` read as `cipher`, `inflate` as `codec`.

- **`cipher`**: `recipe` (below), with optional `key` steps (none: the `key` role's bytes), `iv` steps (only when
  `recipe.iv` is `fromKey`) and `sbox` steps (a 256-byte S-box, AES or Rijndael only).
- **`codec`**: `codec` is an old name (`zlib`, `deflate`, `zstd`, `lz4Frame`, `lz4Block`: a block after its `u32` LE
  size) or an object: `{"codec": "zlib" | "deflate" | "gzip" | "zstd", "level"}`, `lz4Frame`, `lz4Block` and `lzo1x`
  with `sizePrefix` (`none`, `u32le`, `u32be`, `u64le`), `lzma`, `lzma2Raw`, `xz`, `snappy`, `snappyFramed`,
  `brotli` (`quality`), `bzip2` (`level` 1 to 9). Decoding stops at 32 MiB whatever the bytes say. `size` (an `Int`)
  puts the plain size before the compressed bytes, checked when read.
- **`xor`**: the bytes xor `with` (a byte source), repeated. Never a role's bytes.
- **`reverse`**: the bytes in reverse order; `"bits": true` reverses the whole stream bit by bit.
- **`bytewise`**: a byte-level cipher `scheme`; the keyed ones take their key from `key` steps (none: the `key` role).
  - keyed: `xor`, `add`, `sub`, `rotateByKey` (each byte rotated left by its key byte's low 3 bits), `xorChain` and
    `addChain` (`seed`: the byte before the first), `positionXor` (key xor the byte's position);
  - unkeyed: `rotateLeft` (`bits` 0 to 7), `lcg` (`mul`, `inc`, `seed`, `shift` 0 to 3), `xorshift32` (`seed` not
    0), `mt19937` (`seed`). Each xors the data with a keystream byte per data byte.
  - `prng`: a `generator` (`{"kind": "lcg", "mul", "inc", "shift"}`, `xorshift32` or `mt19937`) whose bytes are
    combined by `combine` (`xor` default, `add` or `sub` as the bytes are encrypted); its `seed`, or else the key's
    first 4 bytes, little-endian (keyed then).
  - `xxtea` (16-byte key, all the bytes one block of at least 8 bytes, a multiple of 4; `bigEndian` words), `sbox`
    (a 256-byte permutation key: `c = key[p]`), `addRotate` (`bits`: `c = rotl(p + k, bits)`), and unkeyed
    `swapBytes` (`width` 2, 4 or 8) and `delta` (each byte less the plain byte before it).
- **`armor`**: the bytes kept as text, `text` a [text form](#text-forms).
- **`shuffle`**: blocks of `block` bytes stored in another `order`: `reverse`, `stride` (`step`: plain block
  `j Ã— step mod n`), `xorIndex` (`with`: plain block `j xor with`), or `table` (a table of `count` then each block's
  number, as `Int`s `{"width", "bigEndian"}`, before the blocks), `deal` (`ways`: plain blocks 0, k, 2k, â€¦, then 1,
  k + 1, â€¦), or `keyed` (`hash`: sorted by the HMAC of each block's number, `u32` LE, under the layer's `key` steps,
  none: the `key` role; its steps read no byte of the file). A last short block stays last.
- **`partial`**: inner `layers` over some `ranges`, the rest as it is. Ranges: `first` (`len`), `every` (from
  `start`, in every `block` bytes the first `len`), `list` (up to 16 `Range`s), `from` (`pos` to the end). Each range
  runs by itself, or all of them `joined` as one stream. Inner layers keep the length, but over a `from` range.
- **`group`**: `layers` as one (inside a partial layer, or to be named together).
- **`frame`**: `head` fields, the bytes, `tail` fields, then zeros to a multiple of `align` from the frame's start.
  Fields (`field`): `magic` (`hex`), `length` (`width` 1, 2, 4 or 8, `bigEndian`: where the bytes end; one at most,
  in the head when aligned), `digest` (`hash`, `crc32` too, its first `len` bytes, `reverse`d for a little-endian
  CRC), `zeros` (`len`). Checked when read, written anew when saved.
- **`minSize`**: `layers` over bytes of at least `min` bytes; shorter ones are kept as they are.
- **`script`**: `source`, `lang` (`rhai` default, or `wasm` as base64), `roles` (the roles whose keys it sees).
  [Scripts](#scripts).

Layers nest at most 4 deep; a layer list holds 1 to 8, a recipe 32 in all.

### The cipher layer's recipe

The file is `header` bytes, the encrypted data, then `trailer` bytes. The header and trailer are kept as read, but for
a new nonce or IV, the tags, the size field, the MAC and salts.

| Field | |
|---|---|
| `mode` | `ecb`, `cbc`, `cfb` (`segment` 1 byte to a block), `ofb`, `ctr` (`counter`: `{"offset", "width", "bigEndian"}` within the counter block; `counterStart`: `{"value", "add"}`, the field set to `value` or `value` added; with a short `nonceLen` and no `counter`, the field is the rest of the block), `pcbc`, `cbcCs1`/`cbcCs2`/`cbcCs3` (ciphertext stealing), `ige` (an IV of two blocks), `xts` (`xts`: `{"sector", "first"}`), `gcm`, `ccm`, `eax`, `ocb`, `siv`, `gcmSiv`, or `stream` |
| `cipher` | `{"cipher", "rounds", "blockBits", "effectiveBits", "variant"}`; AES unless said. Any of `aes`, `rijndael`, `camellia`, `aria`, `twofish`, `serpent`, `sm4`, `seed`, `blowfish`, `des`, `tripleDes`, `rc5`, `rc6`, `tea`, `xtea`, `cast5`, `idea`, `rc2`. `variant` swaps words (`swapKeyWords` and `swapBlockWords` both: big-endian TEA/XTEA) or names another S-box, round constants or TEA/XTEA `delta` (an XTEA that subtracts `0x61c88647` uses the standard delta) |
| `stream` | with `mode: stream`: `rc4` (`drop`), `chaCha` (12-byte nonce) or `chaChaDjb` (8-byte), `xChaCha20`, `salsa`, `xSalsa20` (each `rounds` `r8`/`r12`/`r20` where asked, and a start `counter`), `chaCha20Poly1305`, `xChaCha20Poly1305` |
| `kdf` | how the key bytes become the cipher key: `raw`, `sha256`, `digest` (`hash`), `evp` (OpenSSL's `EVP_BytesToKey`, one round), `hkdf` (SHA-256, `salt` a `Span`, `info` text or `infoBy` a header byte that picks it), `pbkdf2` (`iterations`, `prf`, `salt`); each with `len` |
| `freshSalt` | the KDF's salt is made anew with each save |
| `header`, `trailer` | byte counts, at most 64 KiB |
| `iv` | where the IV or nonce is ([below](#iv-and-nonce)) |
| `nonceLen` | the bytes of IV or nonce the file keeps, when not the mode's own (GCM and EAX: 1 to 256) |
| `padded`, `padding` | whole-block modes: `padded` is PKCS#7; else `padding` (`pkcs7`, `zero`, `ansiX923`, `iso10126`, `iso7816`, `none`); with neither, zero-filled to a block and the fill kept |
| `tag`, `tagLen` | a tagged mode's tag over all the data, at a `Pos` (none in chunks); 4 to 16 bytes, 16 unless said (SIV, GCM-SIV: 16; a ChaCha20-Poly1305 tag may be cut) |
| `aadHeader`, `aadZeroSize`, `aad` | additional data: the header (each chunk's too), its size field zeroed, or `{"hex", "outer", "ranges", "zero"}`: constant bytes, then ranges of the bytes the partial layer around it is given (outside what it changes: a plain header before its range), then ranges of its own bytes |
| `tail` | ECB or CBC unpadded: a last short block kept `plain` or `xor`ed with the encryption of the last whole cipher block (the IV, zeros for ECB, when there is none) |
| `unitFromOffset` | XTS in an entry recipe: the first data unit is the entry's offset over this many bytes |
| `chunk` | the data in chunks ([below](#chunks)) |
| `size` | a size field: `{"pos", "width", "bigEndian", "counts"}`, `counts` `plain`, `cipher` or `rest` (every byte after the field) |
| `mac` | an HMAC-SHA256 beside the data ([below](#mac)) |
| `text` | the whole file is text holding the sealed bytes ([text forms](#text-forms)) |

#### IV and nonce

`iv.kind`: `at` (`pos`: in the file, a new one each save), `zero`, `fromKey` (after the key in its key file; with
`iv` steps, made by them), `kdfTail` (the KDF's output after the key: EVP, PBKDF2, a SHA-256 or SHA-512 split in two),
`keyHead` (the key's first bytes), `keyMd5` (MD5 of the key file's bytes), `inputHead` (the key file's first bytes).
ECB and XTS take none (`zero`); chunks with stored nonces take theirs from each chunk.

- Only `at` (or stored chunk nonces) gives a new nonce with each save. Any other keeps the same nonce, as the client
  reads only that one; the app and `check` say this weakens the encryption (GCM-SIV and SIV excepted).
- IV steps give as many bytes as the mode's nonce takes (GCM-SIV's 12, Salsa20's 8), a block when it takes none.
- IV steps made from a role's bytes must end in a hash, HMAC or KDF step (a `take` or `slice` may follow), so the file
  never shows the key.

#### Chunks

`chunk`: each chunk encrypted by itself.

- `size` plain bytes each (of the padded bytes for whole-block modes; with its tag when `countsTag`; the last fewer),
  16 B to 64 MiB, at most 1 Mi chunks. Or `sizeAt`: a header field holding it (`pos`, `width` 2, 4 or 8, `min`,
  `max`).
- Each chunk's nonce from the file's by `nonce`: `xorLe` (its number xor the IV's first 8 bytes, LE), `xorBe` (xor the
  last 8, BE), `addBe` (added to the whole IV, BE), `stored` (before each chunk). Or `rule`: the number xored into or
  added to `width` bytes at `at`, LE or BE. Numbers start at `first`.
- `tags`: `afterChunk`, `afterNonce` (before each chunk's data, after its stored nonce; `beforeChunk` reads as this),
  or `end` (all of them after the last chunk).
- Stored lengths may come from a `table` in the header (`pos`, `count`, `entry`) or a length `prefix` (an `Int`)
  before each chunk; `size` is then what a save cuts the data into.

#### MAC

`mac`: `{"at", "from", "to", "key"}`, an HMAC-SHA256 of the bytes `from` to `to`, kept at `at`; checked when read,
written anew when saved. `key`: `input` (the key bytes the cipher layer's key steps made), `whole`, `firstHalf`,
`secondHalf` (of the key file as its form reads it; Fernet's signing key is the first half), or `aes` (the cipher
key).

#### Text forms

`text` (in a recipe) and `armor` (a layer): `{"kind", "line", "crlf", "finalBreak"}`. `kind`: `base64`,
`base64NoPad`, `base64Url`, `base64UrlNoPad`, `hex`, `hexUpper`, `base32`, `base32NoPad`, `ascii85` (Adobe's, `z` for
four zeros, no delimiters). `line`: characters a line (1 to 64 Ki), none for one
line. Written back alike.

### Key steps

A list of steps makes key, IV or S-box bytes: the first gives the bytes, each after works on them. At most 32 a list.

- Bytes: `bytes` (in place of what there was), `append`, `prepend`, `concat` and `interleave` (`roles`; `unit`
  bytes at a time, 1 unless said).
- Digests and MACs: `hash` (any `HashId`: MD5, SHA-1, SHA-2, SHA-3, Keccak-256, BLAKE2, CRC32; with bytes `before`
  and `after`), `hmac` (`key` over the bytes, or the bytes as key over `message`).
- KDFs: `hkdf`, `pbkdf1`, `pbkdf2` (`prf` any hash), `scrypt` (`n`, `r`, `p`), `bcrypt` (24 bytes; cost 4 to 31),
  `bcryptPbkdf`, `argon2` (`params`: `variant`, `version`, `memoryKib`, `iterations`, `parallelism`; `secret`, `ad`),
  `evp` (`count` rounds; key then IV as OpenSSL splits them).
- Byte work: `xor` and `add` (`with`, repeated), `rotate` (`bits` 0 to 7), `reverse`, `byteSwap` (`width` 2, 4 or 8),
  `take` (`from`..`to`), `slice` (`len` at `at`), `fnv1a` (`bits` 32 or 64, written as `form`), `repeat` (`steps`
  run `times` times over: an iterated hash), `encrypt` (whole blocks in ECB with `cipher` and `key` steps: a key
  made by encrypting a template).
- Key files: `field` (a JSON `pointer` or INI `section.key`; a JSON array of byte values is those bytes), `read` (the
  bytes read as a `KeyForm`), `unwrap` (with the role `with`'s key, or one its `key` steps make: `aesKw`, `aesKwp`,
  `rsaOaepSha1`, `rsaOaepSha256`, `rsaOaepSha256Mgf1Sha1`, `rsaOaepSha512`, `rsaPkcs1` with `len`; an encrypted
  PKCS#8 key's password from the role `password`), `decrypt` (with another cipher, `mode`, `key` and `iv` steps,
  `padding`, `tagLen`).

**Byte sources** (`from`): `text`, `hex`, `role` (the key file bound to it), `file` (`len` bytes at `pos` of the bytes
the layer opens; read from the header or trailer, made anew when saved unless `pin`), `name` (the file's name, or with
`of: "path"` its path in the client; after `prefix`, in `case` `asIs`/`upper`/`lower`, in `encoding`), `param`
(`name`), `rolePart` (`len` bytes at `at` of a key file, within its first MiB), `concat` (`parts`: 2 to 16 sources
joined), `steps` (what a step list makes), `index` (`len` bytes at `pos` of the stored data.sah: a salt kept at its
end, for data.saf and entry recipes). For an `entry` recipe: `entryName` and `entryPath` (folders split by `\`;
`case`; `encoding` to re-encode the name to, `utf8`, `utf16Le`, `utf16Be`, `cp949`, from `stored`, EUC-KR unless
said; a path's `sep`, a `lead`ing separator, its `root` folder `keep` or `drop`), `entryOffset`, `entrySize`,
`entryIndex` (files as the index lists them, from 0), `entryTime` (the index's time field), each number `div`ided
then `add`ed and written as `form` (`u64le` unless said, `u32le`, `u32be`, `u64be`, `text`, `hex8`, `hex8Upper`,
`hex16`, `hex16Upper`); `roleRow` (the entry's row of a key table: `len` bytes at `at + len Ã— entryIndex`, the index
modulo `rows` when given).

### Roles and key forms

A role is `{"name", "about", "form"}`. A recipe is tried only with the key files bound to its roles, never with every
key file. With no roles it takes one, `key`. A key file holds 1 to 16 KiB as key steps hold it; a
larger one (up to 16 MiB) is read in parts only, by `rolePart` or `roleRow`.

`form` says how its key file reads (`text` unless said):

| `kind` | |
|---|---|
| `raw` | the file's bytes |
| `text` | its text, without a UTF-8 BOM and surrounding whitespace |
| `hex` | hex digits; spaces, colons, dashes and line breaks between them ignored, one leading `0x` allowed |
| `base64` | standard or URL-safe, padded or not, whitespace anywhere |
| `zeroXList` | a C list of `0x..` bytes |
| `pem` | the DER bytes inside a PEM block |
| `password` | a password typed in a text file (one trailing line break dropped), re-encoded to `encoding` (`utf8`, `utf16Le`, `utf16Be`, or `{"codePage": "<WHATWG label>"}`) |

The old strings `"text"`, `"bytes"`/`"raw"`, `"hex"`, `"base64"`, `"pem"` and `"0x"` still read.

### Key bytes stay in the key

- A role's bytes may feed key steps freely, but a `xor` layer may not take them, and an IV made from them ends in a
  hash or KDF step.
- **Key-exposing recipes.** A keyed `bytewise` layer whose key carries a role's bytes, or a `script` given roles,
  combines a key with the data directly: anyone who knows part of the content can recover it (`exposes_keys`). A key
  check that states a key the open made is the same. Such a recipe opens, but saves only when its owner allows **key
  writes** for it: the per-recipe switch *Allow key writes* under Keys, `--key-writes` in the CLI. Off, the file opens
  read only with the `KEY_WRITES` reason; on, the save says what it did (`KEY_WRITES_SAVED`).
- **The backstop.** Each save checks that no key it held is written out in clear: a derived key (a hash, KDF, unwrap,
  a cipher's or MAC's key) never shows in any 8 bytes of the output or any 4 bytes of a field the save writes anew; a
  role's own bytes and a key-exposing layer's key show only with key writes allowed. Not caught: a script given a role
  can write anything made from it, which is why a script with roles is key-exposing.
- Literal bytes (`text`, `hex`, params, seeds) are format constants, exported in clear with the recipe.

### Fingerprint (key check)

`fingerprint`: `{"role", "hash", "key", "message", "len", "at"}`. Some formats store a key id: the first `len` bytes
of `hash` over `message`, keyed by (`hmacSha256` default, `hmacSha1`, `hmacSha512`, `hmacMd5`) or followed by (`sha256`,
`sha1`, `md5`: `hash(key || message)`) the key bytes, kept at `at`. The key bytes are the role's own bytes, or what the
`key` steps make. It is checked before any layer runs, in constant time: a wrong key stops the open there. A match says
only that the key is the right one (`keyMatched`), never that the data is. A save writes it anew; a key check in bytes
the first layer changes makes the recipe read only.

### Labels

Every open says how it was verified (`Verification`):

| Label | |
|---|---|
| `verifiedTag` | a tag or HMAC checked under the key, over all of the data |
| `verifiedChunks` | each chunk's tag checked, but nothing tells whether chunks were cut from its end |
| `verifiedStructure` | nothing keyed checked it; the plain bytes read whole (an index parsed), under `verify: parse` |
| `keyMatched` | the file's key check matched; the data itself not verified |
| `unverified` | nothing checked it |
| `verifiedFingerprint` | an owner fingerprint (below) holds the plain index's hash and every entry's, and this client matches all of them; never set by an open alone |
| `ownerConfirmed` | an owner fingerprint holds part of the client (the index only, or some entries) and this client matches all it holds |

An **owner fingerprint** (`sah-owner-fingerprint`, version 1) is kept when the owner says a client opened right
(*This opened right…* in the Keys dialog, `sah-recipe confirm`). It holds hashes only: the SHA-256 of the plain index,
and each entry's path, size and SHA-256 of its plain bytes (all of them when the client's data.saf is beside it). A
later open earns a label from it only when every hash it holds matches; one that holds nothing is refused. A key
profile may keep one.

`keyMatched` and `unverified` count as not verified. A recipe with `verify: tag` opened with no tag over all of it
opens read only.

### Limits

A recipe file holds at most:

- 1 MiB in all; 4096 bytes of text a name, description, role or param;
- 8 layers a list, 32 in all, nested 4 deep; 8 roles, 16 params; 16 ranges a partial layer or additional data;
- 32 steps a list, a `decrypt` step's own steps 3 deep; 16 KiB of key bytes at once;
- 5 000 000 PBKDF2 rounds in all, and KDF work and memory within `studio_crypt`'s bounds (256 MiB, 15 M units);
- offsets, headers and trailers within 64 KiB of an end; chunks 16 B to 64 MiB, at most 1 Mi of them;
- 64 KiB of Rhai script; a WebAssembly module of at most 1 MiB decoded.

A layer may make at most 32 MiB. Partial layers make at most 64 Ki runs each and 256 Ki in an open; a shuffle moves at
most 4 Mi blocks. Every count, offset, length, round count and memory cost is checked before anything runs.

## Scripts

A `script` layer is for what the declarative layers cannot say. Its `lang` is `rhai` or `wasm` (a module, kept as
base64). A Rhai script defines `fn decode(level)`, and `fn encode(level)` to write back; it reads its input with
`archive_bytes(offset, len)` (16 KiB or less a call) and gives its bytes with `output(b)`. It sees the layer's bytes,
the file's name and path, the recipe's params, and the keys of the roles in its `roles` only, as `key(i)` in that
order. It may call the host's ciphers by name (`apply`). The ABI is `crates/studio-script/docs/script-abi.md`.

- **Off unless turned on.** A script runs only when its owner turned scripts on for that recipe (*Allow its scripts to
  run* under Keys, `--scripts` in the CLI). Off, the open fails saying so. The dialog lists the roles each script sees
  before it is turned on.
- **Jailed.** Every script runs in a child process: the studio's (or `sah-recipe`'s) own exe started with
  `--script-host`, in a Windows Job Object and an AppContainer with no capabilities (`crates/studio-jail`). It has no
  network, no file of the user's, no other process, and only `SystemRoot` and `LOCALAPPDATA` in its environment; it
  asks the parent for every read and cipher call. One child serves a whole open or save. No child is started for a
  recipe with no script layer. Elsewhere than Windows a script does not run. A program using the library must say where
  its scripts run (`isolate_with`); until it does, each script is refused.
- **No access** from the language: no files, network, modules, `eval`, `print`, clock or closures; Rhai has no
  arrays, indexing or object maps (bytes are `Bytes` handles).
- **Limits** (each run):
  - 4 000 000 000 units of fuel (Rhai: 100 an operation; about 1 to 6 s of work), and 30 s of wall time shared by all
    of an open's scripts, its reopen on a save included;
  - 256 MiB of memory (Rhai `Bytes` 3/4 of it); the child's committed memory capped by its job;
  - 32 MiB of output (over a whole data.saf 8 times its input and 32 MiB more, at most 16 GiB and the free disk space less
    256 MiB); no entries;
  - Rhai: 8 calls deep, 32 expression levels, 32 variables a frame, 16 arguments a call, 512 functions, strings of
    2048 bytes.
- A script with no `encode` makes the file read only. A script given roles is key-exposing.
- With scripts on, a script's error text is shown as it is: a script from a recipe you do not trust could put the key
  bytes of the roles it sees into it.

A layer with `"roles": ["key"]` that xors with its key (key-exposing):

```rhai
fn decode(level) {
    let n = archive_len();
    let at = 0;
    while at < n {
        let b = archive_bytes(at, 16384);
        xor(b, key(0));
        output(b);
        at += 16384;
    }
}
```

## The Keys dialog

- **Key files.** Add, remove, and optionally state a layout. Only paths are saved, never keys.
- **Recipes.** Import a recipe file, enable or disable it, choose the key file for each role, turn its scripts and key
  writes on (each off by default, per recipe), export it (the recipe only), or remove it. The library keeps where
  each recipe came from and when it was added.
- **A data.sah that does not open.** *What its bytes sayâ€¦* shows the size, entropy, a likely header and trailer, whether
  the encrypted part is whole blocks, repeated blocks (ECB), and known markers (zlib, zstd, LZ4, gzip, OpenSSL
  `Salted__`). *Compare with its plain formâ€¦* takes the same index unencrypted. It finds the header size, and either a
  repeating xor pattern (which opens the whole file) or a stream cipher's keystream (which opens any file made with the
  same key and IV). Nothing is quoted but counts and offsets.
- **Edit / Inspect…** (each recipe), **Edit a recipe file…**, **New recipe…**: the recipe as JSON, checked by the
  engine as it is typed (why it fails, and its notes). *Save to library* or *Export…*. Under it, the **step inspector**
  opens a chosen data.sah or data.saf with the recipe one layer at a time: each layer's sizes, entropy and first 16
  bytes, the layer that fails and why, the last layer whose bytes look structured, and near-miss hints, each with
  *Apply* (a JSON Patch of the recipe). No bytes are shown when a key is under 8 bytes, or the recipe is key-exposing
  or scripted.
- **This opened right…**: once the inspected client opens, writes an owner fingerprint (hashes only) to a file you
  choose, or keeps it in a key profile; *Check against a fingerprint…* shows the label one gives.
- **Key profiles** (`sah-key-profile`, version 1): a name, key files by role and path, recipe files by path, notes and
  an optional owner fingerprint. A field that reads as key bytes is refused. Written only to `.json` files, and over an
  existing file only when it is a profile.

## Command line

`cargo run -p studio-formats --bin sah-recipe -- â€¦`:

```text
sah-recipe test <recipe.json> <data.sah> [--role NAME=PATH]... [--scripts] [--key-writes]
    open with a recipe file, write back, reopen
sah-recipe detect <data.sah> --key PATH...
    open as the app does with these key files, write back, reopen; a found AES layout printed as a recipe file
sah-recipe search <data.sah> --key PATH... [--saf PATH] [--budget SECS]
    the structured search alone (quick); its outcome as JSON
sah-recipe deep <data.sah> --key PATH... [--saf PATH] [--checkpoint PATH] [--budget SECS]
    the deep search; saves its place to the checkpoint and resumes from it
sah-recipe hints <data.sah> [--plain PATH]
    what its bytes say; with its plain form, the keystream
sah-recipe check <recipe.json>
    whether a recipe file reads: its words, roles, whether it writes back, its notes
sah-recipe open <folder> [--recipe FILE]... [--key ROLE=PATH | --key PATH]... [--scripts] [--key-writes] [--json]
    opens <folder>\data.sah and data.saf (whole-file, per-entry and partial recipes) as the app does; prints the label,
    the read-only reason, warnings, the file count, the SHA-256 of the plain data.sah, and per entry its index, path
    (and hex), offset, size and SHA-256 of its plain bytes (read in 1 MiB pieces; a per-entry recipe reads one entry
    at a time)
sah-recipe extract <folder> ... --out DIR
    writes each entry's plain bytes under DIR (DIR new or empty; paths that would leave DIR are refused; an earlier
    copy of a repeated path is skipped)
sah-recipe save <folder> ... --out DIR [--edit ENTRY=FILE]...
    copies data.sah and data.saf into DIR (new or empty; never in place), saves through the recipes there (ENTRY is
    an index or a path; with no --edit, entry 0 is rewritten with its own bytes so a real save happens), reopens the
    copy and reports as open does
sah-recipe compare <folder> ... --reference DIR
    opens both (DIR a plain client) and reports entries whose path or bytes differ, and whether the plain data.sah
    bytes match; it fails (exit 2) only when entries differ (a per-entry recipe stores more bytes, so its plain
    data.sah need not match)
sah-recipe inspect <recipe.json> <file> [--role NAME=PATH]... [--scripts] [--json]
    the file opened one layer at a time: sizes, entropy, first bytes, the failing layer and why, near-miss hints
    with their JSON Patch
sah-recipe convert <layout.json | recipe.json> [--out FILE]
    an old layout (the Keys dialog's) as a recipe file
sah-recipe export <search-outcome.json> [--out FILE]
    the recipe `search` or `deep` found (their JSON output) as a recipe file; its notes said first
sah-recipe import <recipe.json> [--json]
    checked as the app's library takes it: roles, read only or not, key-exposing, script roles, notes
sah-recipe confirm <folder> --recipe FILE --key ROLE=PATH... --out FILE [--profile FILE]
    the client opened, hashed and written as an owner fingerprint; kept in the profile too when given
sah-recipe label <folder> --recipe FILE --key ROLE=PATH... --fingerprint FILE [--json]
    the label a fingerprint (or a profile keeping one) gives the client
sah-recipe profile new <name> --out FILE [--key ROLE=PATH]... [--recipe PATH]... | profile check <file> [--json]
    key profiles: key files by path only; check says which files are found and which recipes read
```

- `--out` never writes over an existing file (the profile `confirm` keeps a fingerprint in is replaced by rename).

- `--role NAME=PATH` (test) and `--key ROLE=PATH` (open and on) bind a key file to a role; `--key ROLE=PATH` binds
  it to that role of every given recipe that names it. A bare `--key PATH` is a key file for the search.
- `--scripts` runs a recipe's script layers; `--key-writes` lets a recipe that combines its key with the data save.
  Both are off unless given.
- `test`, `detect`, `search`, `deep`, `hints` and `check` read files of at most 64 MiB; a search key file holds 1 to
  4096 bytes.
- Ctrl-C stops `search` and `deep` at their next step (a deep search saves its place), and `open`, `extract`, `save`
  and `compare` at the next read (a save is cut back).
- Output never holds a key's bytes, and control characters are blanked. The exit code is 2 on error.

## No format is built in

The studio knows no server's own format: what it opens is what the search finds, a stated layout, or a recipe file. A
layout that needs a secret besides the key (an HKDF label, a passphrase, a script) opens only with its server's recipe
file.

## Security

- **Keys.** Only key paths are kept: in the preferences, in recipe files, and in exports. Key bytes are zeroed after use
  (`zeroize`). Errors, logs and the CLI say how many keys were tried, never their bytes. A save's backstop keeps keys
  out of what it writes (above).
- **Untrusted input.** Every encrypted file, key file, recipe and script is treated as untrusted:
  - Sizes are checked against the real length before anything is allocated from them.
  - Every step is bounded in memory and time; scripts run jailed.
  - Fuzz tests (`encryption/fuzz_tests.rs`) feed random and mutated input to recipe files, files opened with a recipe
    or layout, the search and the help; `crates/studio-sah/tests/fixtures/bad-recipes/` must all be refused without quoting.

## Tests

- **Unit tests.** `cargo test -p studio-sah --lib sah::`. The schema test checks that
  `docs/sah-recipe.schema.json` matches the Rust types.
- **Real clients.** Kept outside the repository, with their key file: open one with `sah-recipe open`, and check it
  against its plain copy with `sah-recipe compare â€¦ --reference DIR`.

## Known limits

- **Zero padding with no size field.** The zeros that fill the last block read as more of the index's tail.
- **Bytes the recipe does not read are not checked.** Without a tag or MAC, tampering with them goes unseen. That
  includes a size field changed to a huge value when the found recipe does not read it: the index opens and the field
  is kept as it was.
- **One CBC chunk numbered from 1.** If an index fits in one such chunk and its reserved bytes are not alike, one
  reserved byte may read changed; when another numbering reads it as likely, the index opens read only.
- **Chunk size of a small index.** When the whole index fits in one chunk, its chunk size cannot be told. The index
  itself is right, but its `data.saf`, if encrypted the same way, may not read: state its recipe.
- **An HMAC that does not check.** Unless a recipe states it, the studio cannot tell such bytes from any other trailer:
  the index opens if it verifies on its own, and those bytes are written back as they were, not made right.
- **CBC chunk numbering.** In CBC with the chunk's number xored into or added to the IV, numbering schemes differ only in
  the low bits of the first block of each later chunk. When two of them both give an index that checks and read some
  bytes otherwise (a letter of a name), which is right cannot be told: the index opens read only and says so. State its
  recipe with its key under Keys to save it.
- **Search time.** The quick search ends at 25 s for all keys together; with many key files or a slow machine the
  costly tiers are not reached. Run `sah-recipe deep`, or state the recipe.
- **A whole data.saf** larger than 64 MiB (32 MiB plain) runs only layers that can start at any byte, and scripts;
  anything else must be an `entry` recipe, which holds each entry in memory (32 MiB plain at most). A whole data.saf's chained-mode save re-encrypts to its end.
- **Whole-unit tails.** Through a block mode or XTS over a whole data.saf, up to a unit less one of zeros lie past the
  last byte a save wrote; no entry reads them.
- **AEAD in chunks over a whole data.saf** is `verifiedChunks` only: a chunk cut from the end is not told.
- **Scripts** run only on Windows (the jail), and a script with roles can write what it is given; its recipe saves only
  with key writes allowed.
- **A proven key** cannot be shown by a client of a few small files, or of evenly spread bytes alone, under a recipe
  with no tag: it opens, and its saves are refused even with the right key. A repeated xor key wrong in only a few of
  its bytes is taken as proven. The check is for honest mistakes (the wrong key file), not for hostile recipes: a script
  that is given the key can write readable bytes under any key, and is believed.
- **`entryTime` and `index`** read only where the open passes them: an entry's time when data.saf is opened through
  its index, the stored data.sah to data.saf and entry recipes.
- **Names stored as their hash** are not language. A script layer reads such an index: it shows each name as the hash's
  hex digits and writes the stored bytes back as they were. A renamed or new file cannot be stored (the hash function
  is the server's), so its save is refused. The test `an_index_of_hashed_names_opens_through_a_script` holds such a
  script. Masked additional data is `aad.zero` ranges.
- **A data.saf laid out anew** (files in another order, gaps, alignment) reads at the offsets its index states; no
  recipe says its layout.
- **Rhai and `String + &String`.** Rhai adds `+` impls for `String`, so in this workspace `String + &String` must be
  written `String + &*s` or `+ s.as_str()`.

## Schema notes and ambiguities

Where `docs/sah-recipe.schema.json` says less than the code, the code is right:

- **LCG `shift` is in bytes, not bits.** `bytewise` `lcg`: before each data byte, `state = state Ã— mul + inc`
  (mod 2^32); the keystream byte is `(state >> (8 Ã— shift)) & 0xFF`, so `shift` 0 to 3 picks byte 0 (lowest) to 3 of
  the new state (`studio-crypt/src/bytewise/prng.rs`). The first byte uses the state after one step from `seed`.
  `shift: 2` with `mul` 214013, `inc` 2531011 is the low byte of MSVC `rand()`; with 1103515245 and 12345 the low byte
  of the C standard's example `rand()`. The schema allows 0 to 255; the check refuses 4 or more.
- **Bounds the schema does not state.** `rotateLeft` and the `rotate` step take 0 to 7 bits, `xorshift32` a seed not 0
  (the schema allows 0 to 255, and 0). `format` must be `"sah-recipe"` and `version` 1. Widths are 1, 2, 4 or 8
  (`Int`, `SizeField`), 2, 4 or 8 (`ChunkSizeAt`, `byteSwap`).
- **Positions are of the layer's own bytes.** `Pos`, `Span`, `Range` and `file` byte sources say "the file"; inside a
  layer list they count in what the outer layers opened to.
- **`target` values.** There are three (`sah`, `saf`, `entry`); a "partial recipe" is a recipe with a `partial` layer,
  not a target. The field's own text says "one entry"; an `entry` recipe runs over each entry.
- **Defaults not shown.** `fingerprint.hash` is `hmacSha256` and a role's `form` is `text` when left out.
- **Field casing.** Fields inside tagged variants keep their Rust names: the `decrypt` step's tag length is
  `tag_len`, not `tagLen` as in a cipher recipe.
- **Aliases not shown.** `kind` `aes`/`stream` (cipher) and `inflate` (codec) read; `tags: "beforeChunk"` reads as
  `afterNonce`.
- **Undescribed values.** The `bytewise` schemes, the key forms, `target`, and modes `gcm`, `ecb`, `cbc`, `ctr`,
  `ofb`, `pcbc`, `ccm`, `cbcCs2`, `cbcCs3` have no text in the schema (`cbcCs1`'s covers all three CTS variants).
- **`verify: tag`** says "an index must still read"; for a `saf` or `entry` recipe there is no index to read.
- **A script in an `entry` recipe** is run at level `sah`, with no entry (`entry_present()` false): it cannot read the
  entry's name or offset as the ABI describes.
- **Rust names in the text.** Descriptions carry Rust links and snake-case names (`[`Recipe::aad_header`]`,
  `from_end`, `size_at`, `info_by`, `[`MAX_OUTPUT`]`) where the JSON names are `aadHeader`, `fromEnd`, `sizeAt`,
  `infoBy`, and the bound is 32 MiB.
