const icons = {
  book: (
    <>
      <path d="M12 6.6C10 5.1 7 4.7 3.6 5.3v12.9c3.4-.6 6.4-.2 8.4 1.3m0-12.9c2-1.5 5-1.9 8.4-1.3v12.9c-3.4-.6-6.4-.2-8.4 1.3m0-12.9v12.9" />
    </>
  ),
  flag: (
    <>
      <path d="M5.6 20.6V4.4m0 0h11.6l-2.6 4.3 2.6 4.3H5.6" />
    </>
  ),
  people: (
    <>
      <circle cx="9" cy="8.6" r="3.2" />
      <path d="M3.2 19.4c.4-3.3 2.8-5.1 5.8-5.1s5.4 1.8 5.8 5.1" />
      <path d="M15.3 5.6a3 3 0 1 1 1.3 5.7M17.1 14.4c2.3.4 3.8 2.2 4.1 5" />
    </>
  ),
  card: (
    <>
      <rect x="3" y="5" width="18" height="14" rx="2.6" />
      <circle cx="9" cy="10.6" r="2" />
      <path d="M5.9 16.1c.5-1.6 1.7-2.5 3.1-2.5s2.6.9 3.1 2.5M14.6 10.1h3.8M14.6 13.4h2.8" />
    </>
  ),
  doc: (
    <>
      <path d="M14 3.6H7.6a2 2 0 0 0-2 2v12.8a2 2 0 0 0 2 2h8.8a2 2 0 0 0 2-2V8z" />
      <path d="M14 3.6V8h4.4M9 12.2h6M9 15.6h4.4" />
    </>
  ),
  tray: (
    <>
      <path d="M3.6 13.4l2.1-6.9A2 2 0 0 1 7.6 5h8.8a2 2 0 0 1 1.9 1.5l2.1 6.9V18a2 2 0 0 1-2 2H5.6a2 2 0 0 1-2-2z" />
      <path d="M3.6 13.4h4.8l1.2 2.2h4.8l1.2-2.2h4.8" />
    </>
  ),
  clock: (
    <>
      <path d="M4.3 12a7.7 7.7 0 1 0 2.3-5.5" />
      <path d="M4.1 4.6v3.8h3.8M12 8.1v4.2l2.8 1.8" />
    </>
  ),
  eye: (
    <>
      <path d="M2.6 12S6 5.9 12 5.9 21.4 12 21.4 12 18 18.1 12 18.1 2.6 12 2.6 12z" />
      <circle cx="12" cy="12" r="2.9" />
    </>
  ),
  plug: (
    <>
      <path d="M9 3.6v4.4M15 3.6v4.4M6.6 8h10.8v2.6a5.4 5.4 0 0 1-10.8 0zM12 16v4.4" />
    </>
  ),
  pause: (
    <>
      <path d="M9.2 6.6v10.8M14.8 6.6v10.8" strokeWidth="2" />
    </>
  ),
  play: (
    <>
      <path d="M8.4 6.1v11.8l9.4-5.9z" />
    </>
  ),
  side: (
    <>
      <rect x="3" y="5" width="18" height="14" rx="2.6" />
      <path d="M9.4 5v14M5.7 8.6h1.5M5.7 11.2h1.5" />
    </>
  ),
  compose: (
    <>
      <path d="M11 4.6H6.6a2 2 0 0 0-2 2v10.8a2 2 0 0 0 2 2h10.8a2 2 0 0 0 2-2V13" />
      <path d="M17.6 3.9a1.9 1.9 0 0 1 2.7 2.7l-8.1 8.1-3.2.8.8-3.2z" />
    </>
  ),
  more: (
    <>
      <circle cx="6" cy="12" r="1.35" fill="currentColor" stroke="none" />
      <circle cx="12" cy="12" r="1.35" fill="currentColor" stroke="none" />
      <circle cx="18" cy="12" r="1.35" fill="currentColor" stroke="none" />
    </>
  ),
  search: (
    <>
      <circle cx="10.5" cy="10.5" r="6.1" />
      <path d="M15.1 15.1 19.9 19.9" />
    </>
  ),
  pencil: (
    <>
      <path d="M15.6 4.8a2 2 0 0 1 2.9 2.9L8.3 17.9l-3.9.9.9-3.9z" />
    </>
  ),
  trash: (
    <>
      <path d="M4.6 6.6h14.8M9.6 6.6V4.9h4.8v1.7M6.6 6.6l.8 12a1.6 1.6 0 0 0 1.6 1.5h6a1.6 1.6 0 0 0 1.6-1.5l.8-12M10.2 10.2v6.2M13.8 10.2v6.2" />
    </>
  ),
  pin: (
    <>
      <path d="M9 3.6h6l-.9 5.5 3 2.9v1.5H6.9V12l3-2.9zM12 13.5v7" fill="currentColor" />
    </>
  ),
  chev: (
    <>
      <path d="m9 6 6 6-6 6" />
    </>
  ),
  back: (
    <>
      <path d="m15 6-6 6 6 6" />
    </>
  ),
  check: (
    <>
      <path d="m5 12.6 4.4 4.4L19 7.4" />
    </>
  ),
  gear: (
    <>
      <circle cx="12" cy="12" r="3" />
      <path d="M12 2.8v2.4M12 18.8v2.4M2.8 12h2.4M18.8 12h2.4M5.5 5.5l1.7 1.7M16.8 16.8l1.7 1.7M5.5 18.5l1.7-1.7M16.8 7.2l1.7-1.7" />
    </>
  ),
  rec: (
    <>
      <circle cx="12" cy="12" r="8.4" />
      <circle cx="12" cy="12" r="3.2" fill="currentColor" />
    </>
  ),
  disk: (
    <>
      <ellipse cx="12" cy="6.6" rx="7.4" ry="2.8" />
      <path d="M4.6 6.6v10.8c0 1.5 3.3 2.8 7.4 2.8s7.4-1.3 7.4-2.8V6.6M4.6 12c0 1.5 3.3 2.8 7.4 2.8s7.4-1.3 7.4-2.8" />
    </>
  ),
  wifi: (
    <>
      <path d="M3.4 9.6a12.4 12.4 0 0 1 17.2 0M6.4 12.7a8 8 0 0 1 11.2 0M9.4 15.8a3.6 3.6 0 0 1 5.2 0" />
      <circle cx="12" cy="18.8" r="1.1" fill="currentColor" stroke="none" />
    </>
  ),
}
export type IconName = keyof typeof icons
export function Icon({ name }: { name: IconName }) {
  return (
    <svg
      viewBox="0 0 24 24"
      aria-hidden="true"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {icons[name]}
    </svg>
  )
}
export function AppIcon() {
  return (
    <svg viewBox="0 0 64 64" className="aic">
      <defs>
        <linearGradient id="ag" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#fff" />
          <stop offset="1" stopColor="#F1F1F3" />
        </linearGradient>
      </defs>
      <rect x="2" y="2" width="60" height="60" rx="14" fill="url(#ag)" stroke="rgba(0,0,0,.12)" />
      <g transform="translate(12 12) scale(1.67)" color="#F7A500">
        <path
          fill="currentColor"
          d="M1.4 9.5 7.7 9.6C8.5 8.1 10 7.5 11.4 8c1.4.5 2.1 1.8 3.3 2.6L22.5 3.8c-1 4.4-3.3 7.6-5.6 9.1.9 1.5 1.9 3.8 2.9 7.2-2.2-1.6-4.2-2.8-6.2-3.5-2.5-.7-4.3-2.3-4.9-4.5-.2-.8-.5-1.5-.9-2zM10.6 9.9a.7.7 0 1 0 0-1.4.7.7 0 0 0 0 1.4z"
          fillRule="evenodd"
        />
      </g>
    </svg>
  )
}
