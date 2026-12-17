//! Real clients whose `data.sah` is scrambled (no `SAH`, file counts stored as `rotl(count, rotation) ^ key`), named by
//! `STUDIO_SCRAMBLED_SAH` (paths split by `;`). Each index parses, walks to its header's file count and refuses to be
//! written; when its `data.saf` is beside it, the client opens through the same path the studio opens a client with and
//! every file's first bytes read in place. Nothing is written. Unset, the test skips.
#![allow(clippy::unwrap_used, clippy::expect_used)]
