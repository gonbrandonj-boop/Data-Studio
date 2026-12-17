import { highlight } from "./filters";

/** `text` with the filter's plain words marked. */
export function Hl({ text, words }: { text: string; words: string[] | undefined }) {
  if (!words?.length) return <>{text}</>;
  return (
    <>
      {highlight(text, words).map((p, i) =>
        p.hit ? (
          <mark key={i} className="rounded-xs bg-gold/30 text-inherit">
            {p.text}
          </mark>
        ) : (
          p.text
        ),
      )}
    </>
  );
}
