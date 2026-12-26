// The rail's drawn marks (Direction D v31): each has a polished edge, a softer plane and a cut line, on one 28-px
// grid. The shapes are the design's own, path for path; their colours come from the rail's tokens (studio.css,
// `.studio-rail`), so a mark lights up with its button and follows the theme.
export type RailPage = "home" | "clients" | "files" | "item" | "monster" | "asset" | "grid" | "lineup" | "shelf";

const SHAPES: Record<RailPage, [base: string, plane: string, line: string]> = {
  files: ["M3 5H25V10H3ZM5 10H23V24H5Z", "M5 11H23V23H5Z", "M3 4H25V10H3ZM5 10V24H23V10M10 14H18V17H10Z"],
  home: [
    "M2 13 14 3 26 13 23 13 23 24 17 24 17 16 11 16 11 24 5 24 5 13Z",
    "M5 13 14 6 23 13V24H17V16H11V24H5Z",
    "M3 13 14 3 25 13M6 13 14 7 22 13M5 14V24H11V16H17V24H23V14",
  ],
  clients: ["M3 7V5H11L14 8H25V22H3Z", "M3 11H26L23 23H3Z", "M3 21V5H11L14 8H24V10M3 23 6 12H26L23 23H3ZM8 16H15"],
  item: [
    "M8 16 20 3 26 2 25 8 12 20 9 19 4 25 2 23Z",
    "M10 18 26 2 24 9 13 20ZM2 23 7 19 9 21 5 26Z",
    "M8 15 20 3 26 2 25 8 13 20M25 3 11 17M4 13 15 24M6 15 7 13 15 21 13 22M7 19 2 23 5 26 9 22",
  ],
  monster: [
    "M3 3 10 9 14 6 18 9 25 3 23 16 19 20 16 25H12L9 20 5 16Z",
    "M4 5 12 12 14 20 16 12 24 5 22 16 17 20 15 24H13L11 20 6 16Z",
    "M3 3 10 9 14 6 18 9 25 3 23 16 19 20 16 25H12L9 20 5 16ZM7 13 11 15M21 13 17 15M12 21H16",
  ],
  asset: ["M14 2 25 8V20L14 26 3 20V8Z", "M14 14 25 8V20L14 26ZM3 8 14 14V26L3 20Z", "M14 2 25 8V20L14 26 3 20V8ZM3 8 14 14 25 8M14 14V26M9 5 19 11"],
  grid: ["M3 5H25V23H3Z", "M3 10H25V23H3Z", "M3 5H25V23H3ZM3 10H25M3 16H25M10 11V23"],
  lineup: ["M3 7H9V21H3ZM11 4H17V24H11ZM19 7H25V21H19Z", "M3 7H9V21H3ZM19 7H25V21H19Z", "M7 7H3V21H7M21 7H25V21H21M10 5 14 3 18 5V21L14 25 10 21Z"],
  shelf: [
    "M3 20H25V24H3ZM6 7H11V18H6ZM13 4H17V18H13ZM19 8 23 7 26 17 22 18Z",
    "M3 20H25V24H3ZM6 7H11V18H6Z",
    "M3 20H25V24H3ZM6 7H10V17H6ZM13 4H17V17H13ZM19 8 23 7 26 17 22 18Z",
  ],
};

/** One mark of the rail, 26 px, kept from a screen reader: its button carries the name. */
export function RailMark({ page }: { page: RailPage }) {
  const [base, plane, line] = SHAPES[page];
  const id = `rail-mark-${page}`;
  return (
    <svg className="rail-mark" width="26" height="26" viewBox="0 0 28 28" aria-hidden="true">
      <defs>
        <linearGradient id={id} x1="10%" x2="65%" y1="0%" y2="100%">
          <stop stopColor="var(--mark-lip)" />
          <stop offset=".55" stopColor="var(--mark-face)" />
          <stop offset="1" stopColor="var(--mark-shade)" />
        </linearGradient>
      </defs>
      <path d={base} fill={`url(#${id})`} />
      <path d={plane} fill="var(--mark-edge)" opacity=".61" />
      <path d={line} fill="none" stroke="var(--mark-wire)" strokeWidth="1.45" strokeLinejoin="round" strokeLinecap="round" />
    </svg>
  );
}
