import { useTheme } from "../lib/useTheme";
import graphite from "../assets/brand/strata-light-680.webp";
import platinum from "../assets/brand/strata-dark-680.webp";

export function Signature() {
  const [theme] = useTheme();
  return (
    <div aria-hidden="true" className="pointer-events-none absolute inset-y-0 right-0 w-[58%] overflow-hidden">
      {/* Four fine tracks follow the bend of the inlay, disappearing under the sculpture. */}
      <svg className="absolute inset-0 size-full" viewBox="0 0 700 300" preserveAspectRatio="none" fill="none">
        <defs>
          <linearGradient id="start-tracks">
            <stop stopColor="var(--color-text-2)" stopOpacity="0" />
            <stop offset=".29" stopColor="var(--color-text-2)" stopOpacity=".23" />
            <stop offset=".65" stopColor="var(--color-gold)" stopOpacity=".12" />
            <stop offset="1" stopColor="var(--color-gold)" stopOpacity="0" />
          </linearGradient>
        </defs>
        {[0, 7, 14, 21].map(y => (
          <path key={y} d={`M0 ${242+y} C300 ${242+y} 224 ${37+y} 560 ${37+y} H700`} stroke="url(#start-tracks)" vectorEffect="non-scaling-stroke" />
        ))}
      </svg>
      <img
        alt=""
        draggable={false}
        src={theme === "light" ? graphite : platinum}
        className="absolute top-1/2 left-[74%] h-[min(92%,22cqw)] aspect-square max-w-none -translate-1/2 [mask-image:linear-gradient(to_right,transparent,black_8%,black_92%,transparent),linear-gradient(transparent,black_6%,black_94%,transparent)] [mask-composite:intersect]"
      />
    </div>
  );
}
