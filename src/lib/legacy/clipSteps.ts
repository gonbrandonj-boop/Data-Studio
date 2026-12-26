// What is typed into the clip panel, as a step of the clip's document (clip.rs) or as the words of why it is none.
// The document refuses the same things itself; here they are said before anything is sent.

export type Three = [number, number, number];

/** One step on a clip, as clip_doc_step takes it. */
export type ClipOp =
  | { op: "trim"; first: number; last: number }
  | { op: "retime"; last: number }
  | { op: "span"; first: number; last: number; frames: number; lossy: boolean }
  | { op: "key"; bone: number; frame: number; turned: Three; moved: Three };

/** The game plays a clip at 30 frames a second (anim.rs FRAMES_PER_SECOND). */
export const FRAMES_A_SECOND = 30;

/** How long `frames` frames after the first take, in seconds to a hundredth. */
export const secondsOf = (frames: number): number => Math.round((frames / FRAMES_A_SECOND) * 100) / 100;

/** The frame a clip of `lastFrame` shows at `seconds`: the nearest whole one. */
export const frameAt = (seconds: number, lastFrame: number): number => Math.min(lastFrame, Math.max(0, Math.round(seconds * FRAMES_A_SECOND)));

/** A whole number of 0 or more that was typed; null for anything else. */
export function wholeOf(text: string): number | null {
  const t = text.trim();
  return /^\d{1,9}$/.test(t) ? Number(t) : null;
}

/** A number that was typed; 0 for an empty box, null for text that is no number. */
export function amountOf(text: string): number | null {
  const t = text.trim().replace(",", ".");
  if (t === "") return 0;
  const n = Number(t);
  return /^[-+]?(\d+\.?\d*|\.\d+)$/.test(t) && Number.isFinite(n) ? n : null;
}

/** The frames `first` to `last` kept, of a clip that runs from 0 to `lastFrame`. */
export function trimOf(first: string, last: string, lastFrame: number): ClipOp | string {
  const [a, b] = [wholeOf(first), wholeOf(last)];
  if (a === null || b === null) return "The first and the last frame to keep are whole numbers.";
  if (b > lastFrame) return `The clip's last frame is ${lastFrame}: there is no frame ${b} to keep.`;
  if (a >= b) return "The first frame to keep comes before the last.";
  if (a === 0 && b === lastFrame) return "Those are the clip's own first and last frame: nothing would be cut.";
  return { op: "trim", first: a, last: b };
}

/** The same motion ending at the frame `last` instead of `lastFrame`. */
export function retimeOf(last: string, lastFrame: number): ClipOp | string {
  const to = wholeOf(last);
  if (lastFrame === 0) return "This clip is one frame: there is no motion to make longer or shorter.";
  if (to === null || to === 0) return "The new last frame is a whole number of 1 or more.";
  if (to === lastFrame) return `The clip ends at frame ${lastFrame} already.`;
  return { op: "retime", last: to };
}

/** One bone's key at one frame, turned and moved by what was typed. */
export function keyOf(bone: string, frame: string, turned: [string, string, string], moved: [string, string, string], lastFrame: number, bones: number): ClipOp | string {
  const [b, f] = [wholeOf(bone), wholeOf(frame)];
  if (b === null || b >= bones) return bones === 0 ? "This clip has no bone." : `The bone is a whole number from 0 to ${bones - 1}.`;
  if (f === null || f > lastFrame) return `The frame is a whole number from 0 to ${lastFrame}.`;
  const [turn, move] = [turned.map(amountOf), moved.map(amountOf)];
  if (turn.some((v) => v === null)) return "A turn is a number of degrees, such as 15 or -7.5.";
  if (move.some((v) => v === null)) return "A move is a number, such as 0.5 or -2.";
  if ([...turn, ...move].every((v) => v === 0)) return "Type a turn or a move: with neither, the key would change nothing.";
  return { op: "key", bone: b, frame: f, turned: turn as Three, moved: move as Three };
}

/** What retiming a part of a clip would do, counted by the document before it is made (clip_span.rs `SpanSeen`). */
export interface SpanSeen {
  lastFrame: number;
  end: number;
  bones: number;
  keysBefore: number;
  keysInside: number;
  keysAfter: number;
  keyedAtFirst: number;
  keyedAtLast: number;
  endsSet: number;
  rounded: number;
  merged: number;
  mergedBones: number;
  anew: number;
  off: number;
  notes: string[];
  /** Why the step is made only when asked to go ahead; null: nothing a key held is lost. */
  lossy: string | null;
}

/** The part typed, as the three numbers the document counts and makes it from: its first and last frame and how
 *  many frames apart they are afterwards. `signed`: the clip has the ANI_V2 signature. */
export function spanTyped(first: string, last: string, frames: string, lastFrame: number, signed: boolean): { first: number; last: number; frames: number } | string {
  const [a, b, to] = [wholeOf(first), wholeOf(last), wholeOf(frames)];
  if (a === null || b === null) return "The part's first and last frame are whole numbers.";
  if (b > lastFrame) return `The clip's last frame is ${lastFrame}: there is no frame ${b}.`;
  if (a >= b) return "The part's first frame comes before its last.";
  if (to === null) return "The new length is a whole number of frames.";
  if (to === 0) return "A part is made 1 frame or more from its first frame to its last. To cut it out, trim the clip.";
  if (to === b - a) return `Frames ${a} to ${b} are ${to} ${to === 1 ? "frame" : "frames"} apart already.`;
  if (!signed && to < 2) return "A clip without a signature holds a bone's keys two frames apart or more: the part is made 2 frames or more long.";
  return { first: a, last: b, frames: to };
}

const some = (n: number, one: string, many: string) => `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

/** What was counted, as the lines shown before the step is made. */
export function spanLines(first: number, last: number, s: SpanSeen): string[] {
  const lines = [
    `The part ends at frame ${s.end} afterwards and the clip at frame ${s.lastFrame}: ${s.lastFrame + 1} frames, ${secondsOf(s.lastFrame)} s.`,
    `${some(s.keysBefore, "key", "keys")} before frame ${first} ${s.keysBefore === 1 ? "stays" : "stay"} where ${s.keysBefore === 1 ? "it is" : "they are"}; ${some(s.keysAfter, "key", "keys")} after frame ${last} ${s.keysAfter === 1 ? "moves" : "move"} along unchanged.`,
    `${s.keyedAtFirst} of ${some(s.bones, "bone", "bones")} ${s.keyedAtFirst === 1 ? "has" : "have"} a key on frame ${first}, ${s.keyedAtLast} on frame ${last}. ${some(s.endsSet, "key is", "keys are")} set at the two ends, holding the pose a bone has there now.`,
    `${some(s.keysInside, "key", "keys")} in the part: ${s.rounded} ${s.rounded === 1 ? "goes" : "go"} to the nearer of two frames, ${s.merged} ${s.merged === 1 ? "lands" : "land"} on a frame another key of the bone lands on.`,
  ];
  if (s.anew > 0) lines.push(`${s.anew} of ${some(s.bones, "bone", "bones")} ${s.anew === 1 ? "gets" : "get"} new keys over the whole clip, because ${s.anew === 1 ? "its" : "their"} own keys, moved, would not show the same motion.`);
  if (s.off > 0) lines.push(`The game would not pose ${s.off} of ${some(s.bones, "bone", "bones")} as before on every whole frame.`);
  if (s.anew === 0 && s.merged === 0) lines.push("Every key keeps the pose it holds, and the game shows the same motion on every whole frame.");
  return lines;
}
