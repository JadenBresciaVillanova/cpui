// SvelteKit's remote functions, run in the browser: the docs' data loaders (data.remote.ts and the
// like) are called as they are, and fetch their files from this server.

const event = { fetch: (url, init) => globalThis.fetch(new URL(url.replace(/^\//, ''), document.baseURI), init) };

export const getRequestEvent = () => event;

/** prerender(fn) and query(fn) or query(schema, fn): a function returning fn's promise, cached by
 * its argument, as SvelteKit caches them. */
function remote(a, b) {
  const fn = b ?? a;
  const schema = b ? a : null;
  const cache = new Map();
  return (arg) => {
    const key = JSON.stringify(arg ?? null);
    if (!cache.has(key)) cache.set(key, Promise.resolve().then(() => fn(schema && schema !== 'unchecked' && schema.parse ? schema.parse(arg) : arg)));
    return cache.get(key);
  };
}

export const prerender = remote;
export const query = remote;
export const command = remote;
export const form = remote;
