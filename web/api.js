// Every call the pages make goes through here, to the routes of docs/API.md and nothing else.
// Opened with ?fake, the answers come from fake.js, a made-up library drawn in code.

export const FAKE = new URLSearchParams(location.search).has('fake');
const BASE = '/api/v1';
let fake = null;

export async function ready() {
  if (FAKE && !fake) fake = await import('./fake.js');
}

export class ApiError extends Error {
  constructor(status, message, needs) {
    super(message || 'the server answered ' + status);
    this.status = status;
    this.needs = needs || '';
  }
}

// call('GET', '/find?q=tent') answers the parsed JSON, a Blob for a picture or tar, or null for 204.
export async function call(method, path, body) {
  const url = BASE + path;
  let status, data;
  const headers = {};
  if (method !== 'GET') headers['X-Afk'] = '1';
  if (body !== undefined) headers['Content-Type'] = 'application/json';
  if (FAKE) {
    await ready();
    ({ status, data } = await fake.handle(method, url, body, headers));
  } else {
    const res = await fetch(url, {
      method, headers, credentials: 'same-origin', priority: 'high',  // ahead of pictures queued for a socket
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    status = res.status;
    const type = res.headers.get('Content-Type') || '';
    if (status === 204) data = null;
    else if (type.includes('json')) data = await res.json().catch(() => ({}));
    else data = await res.blob();
  }
  if (status >= 400) {
    const d = data && !(data instanceof Blob) ? data : {};
    throw new ApiError(status, d.error, d.needs);
  }
  return data;
}

// The address of a picture or sound route, for an <img> or <audio>. The fake draws it there and then.
export function src(path) {
  const url = BASE + path;
  return FAKE ? fake.draw(url) : url;
}

export const q = encodeURIComponent;
