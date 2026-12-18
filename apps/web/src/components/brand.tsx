import type { CSSProperties } from "react";

interface LogoProps {
  className?: string;
  height?: number;
  title?: string;
}

function MaskedSvg({
  src,
  viewWidth,
  viewHeight,
  height,
  className,
  title,
}: {
  src: string;
  viewWidth: number;
  viewHeight: number;
  height: number;
  className?: string;
  title?: string;
}) {
  const width = Math.round((height * viewWidth) / viewHeight);
  const style: CSSProperties = {
    display: "inline-block",
    flexShrink: 0,
    width,
    height,
    backgroundColor: "currentColor",
    WebkitMaskImage: `url("${src}")`,
    maskImage: `url("${src}")`,
    WebkitMaskRepeat: "no-repeat",
    maskRepeat: "no-repeat",
    WebkitMaskSize: "contain",
    maskSize: "contain",
    WebkitMaskPosition: "center",
    maskPosition: "center",
  };
  return (
    <span
      className={className}
      style={style}
      role={title ? "img" : undefined}
      aria-label={title}
      aria-hidden={title ? undefined : true}
    />
  );
}

/** Symbol only: ring with the diagonal blade. Follows currentColor. */
export function OrbitraMark({ className, height = 32, title }: LogoProps) {
  return (
    <MaskedSvg
      src="/brand/orbitra-mark.svg"
      viewWidth={1655}
      viewHeight={1273}
      height={height}
      className={className}
      title={title}
    />
  );
}

/** ORBITRA lettering only. Follows currentColor. */
export function OrbitraWordmark({ className, height = 14, title }: LogoProps) {
  return (
    <MaskedSvg
      src="/brand/orbitra-wordmark.svg"
      viewWidth={2282}
      viewHeight={404}
      height={height}
      className={className}
      title={title}
    />
  );
}

/** Stacked lockup, symbol above lettering. */
export function OrbitraLockup({ className, height = 120, title = "Orbitra" }: LogoProps) {
  return (
    <MaskedSvg
      src="/brand/orbitra-logo.svg"
      viewWidth={2282}
      viewHeight={1889}
      height={height}
      className={className}
      title={title}
    />
  );
}
