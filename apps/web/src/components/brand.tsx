interface LogoProps {
  className?: string;
  height?: number;
  title?: string;
}

/** Matched halves: the two sides of a split tally. Left follows currentColor. */
export function OrbitraMark({ className, height = 32, title }: LogoProps) {
  return (
    <svg
      className={className}
      width={height}
      height={height}
      viewBox="0 0 100 100"
      style={{ display: "inline-block", flexShrink: 0 }}
      role={title ? "img" : undefined}
      aria-label={title}
      aria-hidden={title ? undefined : true}
    >
      <path fill="currentColor" d="M22 4H46V32H66V68H46V96H22A18 18 0 0 1 4 78V22A18 18 0 0 1 22 4Z" />
      <path fill="#1769aa" d="M54 4H78A18 18 0 0 1 96 22V78A18 18 0 0 1 78 96H54V76H74V24H54Z" />
    </svg>
  );
}
