export function Mark({ small = false }: { small?: boolean }) {
  return (
    <svg
      className={small ? "mark small" : "mark"}
      viewBox="0 0 36 36"
      width={small ? 22 : 28}
      height={small ? 22 : 28}
      aria-hidden="true"
    >
      <path className="sun" d="M10.5 25.5a7.5 7.5 0 0 1 15 0Z" fill="var(--clay)" />
      <path
        d="M4.5 25.5H31.5M18 6.5v3.5M8 11.5l2.6 2M28 11.5l-2.6 2"
        fill="none"
        stroke="var(--ink)"
        strokeWidth="2.5"
        strokeLinecap="round"
      />
    </svg>
  );
}
