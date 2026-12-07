// Shared by the Svelte scenes, as shell.jsx is by the React ones.

export const statusVariant = ['default', 'secondary', 'outline', 'destructive'];

/** Rows built beyond the visible ones, on each side: one screen, as CPUI's list and table do. */
export const overscan = () => Math.ceil(window.innerHeight / 32);
