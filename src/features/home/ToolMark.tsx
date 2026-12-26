// The drawn marks of Home's tools, as Direction D v31 draws them: a blade, a pair of wings, a cut solid, a sheet with
// its check, a hand of cards, a shield with a clock. They are drawings, not pictures of anything in a client; each
// keeps its own colours in both themes, as the design's do.
import { useId } from "react";

export type ToolArt = "blade" | "wings" | "solid" | "sheet" | "cards" | "shield";

const STOPS = [0, 0.47, 1];
/** The three tones of a solid, a sheet, cards and a shield: light, middle, deep. */
const TONES: Record<Exclude<ToolArt, "blade" | "wings">, [string, string, string]> = {
  solid: ["#cbffff", "#53dbeb", "#0c5fbe"],
  sheet: ["#deffef", "#4ee3a4", "#116f78"],
  cards: ["#fff7da", "#f7ba62", "#bb5129"],
  shield: ["#e9f5ff", "#739fff", "#394acf"],
};

function Creative({ wings }: { wings: boolean }) {
  const uid = useId().replace(/[^a-z0-9]/gi, "");
  const fill = (i: number) => `url(#${uid}${i})`;
  const ramps = [
    [wings ? "#ffefff" : "#f4fcff", wings ? "#ad8bff" : "#7ed0ff", wings ? "#6432d3" : "#1458b9"],
    ["#ffffff", "#c7dbfc", "#698fc9"],
    ["#b7ffff", "#52bbff", "#1d48d3"],
  ];
  return (
    <svg viewBox="0 0 112 82" aria-hidden="true" className="tool-mark">
      <defs>
        {ramps.map(([a, b, c], i) => (
          <linearGradient key={i} id={`${uid}${i}`} x1=".25" x2=".62" y2=".96">
            <stop stopColor={a} />
            <stop offset=".45" stopColor={b} />
            <stop offset="1" stopColor={c} />
          </linearGradient>
        ))}
      </defs>
      {wings ? (
        <g strokeLinejoin="round">
          {[1, -1].map((k) => (
            <g key={k} transform={`translate(56,0) scale(${k} 1)`}>
              {[0, 1, 2, 3].map((j) => (
                <g key={j} transform={`rotate(${j * 14},5,49)`}>
                  <path d="M3 43L19 25L50 6L42 24L20 43L5 54Z" fill={fill(j % 2)} stroke="#c9dfff" strokeWidth=".8" />
                  <path d="M5 51L50 6L29 35Z" fill="#1b226a" opacity=".64" />
                  <path d="M5 51L32 29L45 15L32 34Z" fill="#e1ddff" />
                </g>
              ))}
              <path d="M4 43L16 33L28 29L20 43L5 56Z" fill={fill(2)} stroke="#d5edff" strokeWidth=".8" />
            </g>
          ))}
          <path d="M56 26L68 46L56 70L44 46Z" stroke="#ddeaff" fill="#272965" strokeWidth="1.6" />
          <path d="M56 31L65 46L56 63L47 46Z" fill={fill(0)} />
          <path d="M56 31L47 46H56Z" fill="#fff" />
          <path d="M56 62L65 46H56Z" fill="#633cc4" />
        </g>
      ) : (
        <g transform="translate(57 39) rotate(49)" strokeLinejoin="round">
          <path d="M0 -50L7 -29L6 16L-6 16L-7 -29Z" stroke="#d7ebff" fill={fill(1)} />
          <path d="M0 -50V15L6 12L7 -29Z" fill="#3672c3" />
          <path d="M0 -34L3 -26L2 10H-2L-3 -26Z" fill="#e5faff" />
          <path d="M0 -25L1 10H-1Z" fill="#2ea0ff" />
          <path d="M-3 16V40H3V16" fill="#24489a" stroke="#bcdfff" />
          {[24, 28, 32, 36].map((y) => (
            <path key={y} d={`M-3 ${y}l6 -2`} stroke="#b4dcff" />
          ))}
          <path d="M-26 4L-11 10L-14 0L0 12L14 0L11 10L26 4L18 19L6 20L0 26L-6 20L-18 19Z" fill={fill(0)} stroke="#d7ebff" />
          <path d="M-26 4L-18 19L-2 16L-16 14Z M26 4L18 19L2 16L16 14Z" fill="#144286" />
          <path d="M0 5L7 15L0 24L-7 15Z M0 37L5 42L0 48L-5 42Z" stroke="#f9fcff" fill={fill(2)} />
          <path d="M0 6V18L-6 15Z" fill="white" />
        </g>
      )}
    </svg>
  );
}

function Tool({ art }: { art: Exclude<ToolArt, "blade" | "wings"> }) {
  const uid = useId().replace(/[^a-z0-9]/gi, "");
  const [hi, mid, lo] = TONES[art];
  const a = `url(#${uid}a)`, b = `url(#${uid}b)`;
  const ramps = [[hi, mid, lo], [mid, lo, "#111b38"]];
  return (
    <svg viewBox="0 0 108 80" aria-hidden="true" className="tool-mark">
      <defs>
        {ramps.map((ramp, j) => (
          <linearGradient key={j} id={`${uid}${"ab"[j]}`} x1={j === 1 ? ".2" : "0"} y1="0" x2={j === 1 ? ".8" : ".35"} y2="1">
            {ramp.map((v, i) => (
              <stop key={i} offset={STOPS[i]} stopColor={v} />
            ))}
          </linearGradient>
        ))}
      </defs>
      <g fill="none" stroke={mid} strokeWidth=".6" opacity=".36">
        <circle cx="54" cy="40" r="33" strokeDasharray="6 9" />
        <path d="M4 33H104M4 50H104M18 4V76M90 4V76" strokeDasharray="9 7 3 22" />
      </g>
      {art === "solid" ? (
        <g stroke={hi} strokeLinejoin="round">
          <path d="M54 6L87 23L83 56L54 74L25 56L21 23Z" fill={b} />
          <path d="M54 6L87 23L54 41L21 23Z" fill={a} />
          <path d="M54 6V41L87 23Z" fill={mid} />
          <path d="M54 41V74L25 56L21 23Z" fill={a} opacity=".74" />
          <path fill="none" d="M54 6L54 41L83 56M54 41L25 56M87 23L69 49L54 74M21 23L39 49L54 74" opacity=".72" />
          {[[54, 6], [87, 23], [54, 41], [21, 23], [25, 56], [54, 74], [83, 56]].map(([x, y]) => (
            <circle key={`${x}-${y}`} cx={x} cy={y} r="2.5" fill="#fff" stroke={mid} />
          ))}
        </g>
      ) : art === "sheet" ? (
        <g transform="matrix(1 0 -.08 1 3 0)">
          <rect x="19" y="14" width="70" height="55" rx="6" fill={b} stroke={mid} />
          <rect x="19" y="10" width="70" height="54" rx="6" fill={b} stroke={hi} strokeWidth="1.4" />
          <path d="M25 10H83Q89 10 89 16V22H19V16Q19 10 25 10Z" fill={a} />
          <path d="M19 22H89M19 36H89M19 50H89M37 22V64M62 22V64" stroke={hi} fill="none" opacity=".72" />
          <path d="M20 36H88V50H20Z" fill={a} opacity=".84" />
          <path d="M24 29H32M24 43H32M24 57H32" stroke={hi} strokeWidth="2" />
          <circle cx="78" cy="56" r="14" fill="#103340" stroke={hi} />
          <path d="M72 54L78 60L86 49" stroke={mid} strokeWidth="3" fill="none" strokeLinecap="round" strokeLinejoin="round" />
        </g>
      ) : art === "cards" ? (
        <g stroke={hi}>
          {[-14, 0, 14].map((v, j) => (
            <g key={v} transform={`translate(${v} ${j === 1 ? -3 : 2}) rotate(${v} 54 40)`}>
              <rect x="34" y="12" width="40" height="55" rx="4" fill={b} />
              <path d="M39 18H69V60H39Z" fill="#3b211a" opacity=".56" stroke={mid} />
            </g>
          ))}
          <g transform="rotate(-4 59 37)">
            <rect x="40" y="13" width="40" height="55" rx="4" fill={a} />
            <path d="M45 19H75V62H45Z" fill={b} />
            <path d="M60 21L70 37L60 54L50 37Z" fill={a} />
            <path d="M60 21V54L50 37Z" fill={hi} />
            <path d="M53 57H67" strokeWidth="2" />
          </g>
        </g>
      ) : (
        <g strokeLinejoin="round" stroke={hi}>
          <path fill={b} d="M54 6Q70 16 85 16L84 34Q85 58 54 74Q23 58 24 34L23 16Q38 16 54 6Z" />
          <path fill={a} d="M54 6V74Q23 58 24 34L23 16Q38 16 54 6Z" />
          <circle cx="54" cy="38" r="20" fill="#172c5d" strokeWidth="1.3" />
          <path d="M54 25V38L64 44" fill="none" strokeWidth="3" strokeLinecap="round" />
          <circle cx="54" cy="38" r="2" fill={hi} />
          <path d="M30 38a24 24 0 0 0 45 12L79 53M79 53L77 44L68 50" fill="none" stroke={mid} strokeWidth="2.4" />
        </g>
      )}
    </svg>
  );
}

export function ToolMark({ art }: { art: ToolArt }) {
  return art === "blade" || art === "wings" ? <Creative wings={art === "wings"} /> : <Tool art={art} />;
}
