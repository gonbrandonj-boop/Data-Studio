import lettering from "../assets/brand/wordmark.svg";
import small from "../assets/brand/brand-128.png";
import large from "../assets/brand/brand-3d.png";
import { cx } from "./ui/primitives";

/** The studio's mark: the dimensional blue and silver S of Direction D v31, the picture itself, never redrawn. Its
 *  edges are clear and it keeps its square. Up to 64 px it is the 128-px picture, above that the 512-px one (the
 *  same two files as the program's icons, byte for byte: tests/ui/frame.test.ts). */
export function Mark({ size, className }: { size: number; className?: string }) {
  return <img src={size <= 64 ? small : large} alt="" width={size} height={size} draggable={false} className={cx("shrink-0 select-none", className)} />;
}

// Both halves use the same contour. A solid edge keeps each cut legible at window-chrome sizes.
const STRAND = "M977 12V83H455C258 83 126 172 126 283C126 352 181 407 267 439C203 394 173 356 173 305C173 207 309 120 471 120H903V190H477C338 190 228 246 228 323C228 385 283 429 395 463C307 418 273 377 273 338C273 270 377 227 481 227H830V297H483C379 297 319 319 319 356C319 408 407 414 545 429C795 456 975 517 975 721C975 594 762 540 500 501C238 462 25 406 25 279C25 121 207 12 448 12H977Z";

export function Wordmark({ className }: { className?: string }) {
  return (
    <span
      aria-hidden="true"
      className={cx("block aspect-[1019/110] bg-current", className ?? "w-full")}
      style={{ mask: `url("${lettering}") center / contain no-repeat` }}
    />
  );
}

/** `compact`: the mark alone, for the rail collapsed to icons. */
export function Brand({ compact = false }: { compact?: boolean } = {}) {
  return (
    <div
      role="img"
      aria-label="Data Studio"
      className={cx("flex max-w-full items-center text-text-0", compact ? "w-7" : "w-[178px]")}
    >
      <svg aria-hidden="true" viewBox="0 0 1000 1000" className={cx("shrink-0", compact ? "w-full" : "mr-[5.5%] w-[16%]")}>
        <path d={STRAND} fill="currentColor" fillRule="evenodd" />
        <path d={STRAND} fill="var(--background-color-gold)" fillRule="evenodd" transform="rotate(180 500 500)" />
      </svg>
      {!compact && <Wordmark className="min-w-0 flex-1" />}
    </div>
  );
}
