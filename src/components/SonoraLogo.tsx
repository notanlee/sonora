import { useId } from "react";

export interface SonoraLogoProps {
  className?: string;
  size?: number;
}

export function SonoraLogo({ className, size }: SonoraLogoProps) {
  const uid = useId().replace(/:/g, "");
  const bgId = `sonora-bg-${uid}`;
  const sheenId = `sonora-sheen-${uid}`;
  const edgeId = `sonora-edge-${uid}`;
  const clipId = `sonora-clip-${uid}`;

  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 512 512"
      width={size}
      height={size}
      fill="none"
      aria-hidden="true"
      className={className}
    >
      <defs>
        <linearGradient
          id={bgId}
          x1="48"
          y1="12"
          x2="464"
          y2="500"
          gradientUnits="userSpaceOnUse"
        >
          <stop offset="0%" stopColor="#FA2D48" />
          <stop offset="55%" stopColor="#EB223E" />
          <stop offset="100%" stopColor="#D81B38" />
        </linearGradient>
        <linearGradient
          id={sheenId}
          x1="256"
          y1="12"
          x2="256"
          y2="188"
          gradientUnits="userSpaceOnUse"
        >
          <stop offset="0%" stopColor="#FFFFFF" stopOpacity="0.14" />
          <stop offset="100%" stopColor="#FFFFFF" stopOpacity="0" />
        </linearGradient>
        <linearGradient
          id={edgeId}
          x1="256"
          y1="12"
          x2="256"
          y2="260"
          gradientUnits="userSpaceOnUse"
        >
          <stop offset="0%" stopColor="#FFFFFF" stopOpacity="0.34" />
          <stop offset="100%" stopColor="#FFFFFF" stopOpacity="0.04" />
        </linearGradient>
        <clipPath id={clipId}>
          <rect x="12" y="12" width="488" height="488" rx="114" />
        </clipPath>
      </defs>

      <g clipPath={`url(#${clipId})`}>
        <rect x="12" y="12" width="488" height="488" rx="114" fill={`url(#${bgId})`} />
        <rect x="12" y="12" width="488" height="488" rx="114" fill={`url(#${sheenId})`} />
        <rect
          x="13.5"
          y="13.5"
          width="485"
          height="485"
          rx="112.5"
          stroke={`url(#${edgeId})`}
          strokeWidth="3"
        />
      </g>

      <path
        d="M 98.4 192.3 A 170 170 0 0 1 197.9 96.3"
        stroke="#FFFFFF"
        strokeOpacity="0.86"
        strokeWidth="32"
        strokeLinecap="round"
      />
      <path
        d="M 413.6 319.7 A 170 170 0 0 1 314.1 415.7"
        stroke="#FFFFFF"
        strokeOpacity="0.86"
        strokeWidth="32"
        strokeLinecap="round"
      />
      <path
        d="M 332 168 C 292 128, 186 138, 186 198 C 186 254, 326 258, 326 314 C 326 374, 220 384, 180 344"
        stroke="#FFFFFF"
        strokeWidth="46"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
