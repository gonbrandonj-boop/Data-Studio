// Which build this is, in words, for About: the revision of the source it was made from, as the studio itself says it
// (src-tauri edition.rs `Build`). What git did not say is said as not known. Pure: no React, no Tauri.

export interface Build {
  version: string;
  /** The revision's first twelve digits; null: built outside a git checkout. */
  revision: string | null;
  release: boolean;
  /** Of a release build: every file as the revision has it. Null: not known. */
  clean: boolean | null;
}

export function buildWords(build: Build): string {
  if (!build.revision) return "Not known: it was built outside a git checkout";
  if (!build.release) return `${build.revision}, a development build: not a release`;
  if (build.clean === true) return build.revision;
  if (build.clean === false) return `${build.revision}, with changes that are in no revision`;
  return `${build.revision}; whether its files are that revision's is not known`;
}
