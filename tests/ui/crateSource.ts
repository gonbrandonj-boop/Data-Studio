import { readdirSync, readFileSync } from "node:fs";

const CRATES = new URL("../../crates/", import.meta.url);

/** A source file of the workspace crate whose name ends with `-<part>`. */
export const crateSource = (part: string, path: string): string =>
  readFileSync(new URL(`${readdirSync(CRATES).find((c) => c.endsWith(`-${part}`))}/${path}`, CRATES), "utf8");
