# Questions for the owner

Choices that were not the builder's to make. Each has the options, what was done meanwhile, and a recommendation.
Work goes on around them.

## 1. Must the editor's interface be a native Rust one?

The specification's first milestone asks for "a professional native Rust editor interface", and section 2 recommends
wgpu, winit and egui with docking. The same specification says: "If a Rust project already exists, inspect its
architecture … Preserve working functionality and extend the existing architecture", and calls its technologies
"recommended, subject to existing project compatibility".

What exists: a Rust program (Tauri 2) whose interface is a web page (React), with two 3D pictures: "Studio"
(three.js, in the page) and "Game" (Direct3D 11, a Rust child process drawing as the client does).

- **A. Keep and extend what exists** (done meanwhile, and recommended). Every requirement is built into the Data
  Studio. The line "native Rust editor interface" then stays not met as written, and `ACCEPTANCE.md` says so.
- **B. A new native editor** (wgpu, winit, egui, the named crates, a `world-editor` command). The format readers and
  writers in `crates/` would be reused; every panel, tool, picture and test of the interface would be built again,
  and the two editors would have to be kept in step or the old one dropped.
- **C. Native where it shows most:** keep the Data Studio, and make the Game picture (already Rust and Direct3D)
  the editing viewport with its own Rust-drawn handles, leaving lists and panels in the page.

Why A: the specification's own rule for an existing project, and nothing that works is thrown away. B is the only
one that meets the line word for word; it is months of rebuilding before any new requirement is met.

## 2. May the list of a map's placed things be merged into this branch?

The searchable object list (first milestone; `ROADMAP.md`, gap 2) was built in its own session on the branch
`refs/heads/claude/magical-matsumoto-c280a9` (commits `170453a` and `c97f7a9`), not pushed. It is not in this
branch's build and has not been run or checked here. It also changed `ROADMAP.md` and `MapPage.tsx`, which this
branch changed too, so the merge needs both sets of changes put together by hand.

- **Merge it here** (recommended), then run it on a real client and review the joined result.
- Leave it apart.

Nothing was merged meanwhile: a merge of another session's branch waits for the owner's word.
