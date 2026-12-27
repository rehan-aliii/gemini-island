import { useId } from "react";

interface GeminiSparkleProps {
  className?: string;
}

export function GeminiSparkle({ className = "h-4 w-4" }: GeminiSparkleProps) {
  const gradId = useId();
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      className={className}
      aria-hidden="true"
    >
      <defs>
        <linearGradient
          id={gradId}
          x1="2"
          y1="2"
          x2="22"
          y2="22"
          gradientUnits="userSpaceOnUse"
        >
          <stop offset="0%" stopColor="#60A5FA" />
          <stop offset="52%" stopColor="#818CF8" />
          <stop offset="100%" stopColor="#C084FC" />
        </linearGradient>
      </defs>
      <path
        d="M12 1.8C12 7.45 16.55 12 22.2 12C16.55 12 12 16.55 12 22.2C12 16.55 7.45 12 1.8 12C7.45 12 12 7.45 12 1.8Z"
        fill={`url(#${gradId})`}
      />
    </svg>
  );
}
