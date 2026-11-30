import { useId } from "react";
export default function RouteArtwork({
  variant,
}: {
  variant: "smart" | "blocked" | "global";
}) {
  const id = useId().replace(/:/g, "");
  return (
    <svg
      className={`route-artwork artwork-${variant}`}
      viewBox="0 0 260 135"
      aria-hidden="true"
    >
      <defs>
        <pattern
          id={`dots${id}`}
          width="5"
          height="5"
          patternUnits="userSpaceOnUse"
        >
          <circle cx="2" cy="2" r="1.15" fill="currentColor" />
        </pattern>
        <mask id={`mask${id}`}>
          <rect width="260" height="135" fill="black" />
          {variant === "smart" ? (
            <>
              <path
                d="M-20 108Q70 15 154 70T290 30"
                fill="none"
                stroke="white"
                strokeWidth="42"
              />
              <path
                d="M-20 135Q80 45 167 102T290 65"
                fill="none"
                stroke="white"
                strokeWidth="14"
              />
            </>
          ) : variant === "blocked" ? (
            <>
              <path
                d="M125 9l49 19v35c0 28-23 50-49 63-27-13-50-35-50-63V28z"
                fill="white"
              />
              <path d="M121 29L101 70h24l-9 34 37-48h-26l10-27z" fill="black" />
            </>
          ) : (
            <>
              <circle cx="130" cy="68" r="57" fill="white" />
              <ellipse
                cx="130"
                cy="68"
                rx="25"
                ry="57"
                fill="none"
                stroke="black"
                strokeWidth="6"
              />
              <path
                d="M74 68h112M84 40h92M84 96h92"
                stroke="black"
                strokeWidth="5"
              />
            </>
          )}
        </mask>
        <linearGradient id={`fade${id}`} x1="0" x2="1">
          <stop stopColor="#fff" />
          <stop offset="1" stopColor="#fff" stopOpacity=".15" />
        </linearGradient>
      </defs>
      <rect
        width="260"
        height="135"
        fill={`url(#dots${id})`}
        mask={`url(#mask${id})`}
      />
      <rect width="260" height="135" fill={`url(#fade${id})`} opacity=".02" />
    </svg>
  );
}
