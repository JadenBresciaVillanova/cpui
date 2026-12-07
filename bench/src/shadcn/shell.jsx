// The page frame every shadcn scene shares: a 48 px header, as in the CPUI scenes.

export const statusVariant = ['default', 'secondary', 'outline', 'destructive'];

/** Rows built beyond the visible ones, on each side: one screen, as CPUI's list and table do. */
export const overscan = () => Math.ceil(window.innerHeight / 32);

export function Shell({ title, detail, children }) {
  return (
    <div className="flex h-full flex-col">
      <header className="flex h-12 shrink-0 items-center gap-3 px-4">
        <h1 className="text-lg font-semibold">{title}</h1>
        <span className="text-muted-foreground text-sm">{detail}</span>
      </header>
      <div className="flex min-h-0 flex-1 flex-col">{children}</div>
    </div>
  );
}
