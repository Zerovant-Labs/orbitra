/** Placeholders for backend-fetched data, drawn in the same open style as the real components. */
export function Bone({ w = "100%", h = 12 }: { w?: number | string; h?: number }) {
  return <span className="bone" style={{ width: w, height: h }} />;
}

export function SkeletonRows({ rows = 4 }: { rows?: number }) {
  return (
    <ul className="bone-rows" aria-hidden="true">
      {Array.from({ length: rows }, (_, i) => (
        <li key={i}>
          <span className="bone dot" />
          <div>
            <Bone w={`${58 - (i % 3) * 9}%`} h={13} />
            <Bone w={`${82 - (i % 4) * 8}%`} h={10} />
          </div>
          <Bone w={72} h={18} />
        </li>
      ))}
    </ul>
  );
}

export function PageSkeleton({ label, stats }: { label?: string; stats?: boolean }) {
  return (
    <section className="page-skeleton" role="status" aria-busy="true" aria-label="Loading records">
      {label ? <p className="small">{label}</p> : null}
      {stats ? (
        <div className="bone-stats" aria-hidden="true">
          {[0, 1, 2, 3].map((i) => (
            <div key={i}>
              <span className="bone dot" />
              <Bone w="62%" />
              <Bone w={46} h={30} />
              <Bone w="44%" h={10} />
            </div>
          ))}
        </div>
      ) : null}
      <SkeletonRows rows={5} />
    </section>
  );
}
