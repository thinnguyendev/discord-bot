# Discord Control UI

Same UI stack as CLI Proxy API: React 19, TypeScript 6, Vite 8, Motion, Zustand, SCSS and Bun 1.3.14. Reusable controls and theme tokens come from the local @tnvn/cli-ui workspace; see shared/cli-ui/README.md for source synchronization.

```sh
bun install --frozen-lockfile
bun run verify
```

Vite emits hashed JS/CSS into ../web. The Rust build embeds those assets in the executable. Node/Bun are build tools only.

- BrowserRouter keeps the existing /dashboard, /guilds, /music, /logs, /settings paths.
- services/api.ts owns the Go API contract, cookie auth and session expiration.
- services/useResource.ts caches successful responses, cancels obsolete requests, retries refresh queued during an in-flight request and invalidates cache on logout.
- Motion animates route entrance, sidebar active state, tab indicators and toast presence. Inputs stay mounted during background refresh; modal and dropdown keyboard/focus behavior are retained from CLI controls.
- prefers-reduced-motion disables spatial animations and CSS transitions.
- No CLI management API key, provider credentials or CLI backend code is imported.

## Pulse UI

- `src/main.tsx` renders the public page or lazy-loads `src/Admin.tsx`. Links between them use document navigation. Keep the public path independent of the admin router, authentication and polling.
- `src/styles/pulse.scss` adapts existing M3 and CLI primitives. `Home.scss` is self-contained; `Player.scss` sizes the controls and queue against the available panel width. Fonts are bundled locally and must not be inlined under the Go CSP.
- `src/services/catalog.json` feeds the public catalog and Rust command registration. The Bun test checks that commands and argument names from the original Go implementation are still present.
- The mini player consumes `/status` snapshots. Do not add a second polling timer. Schedules and statistics retain `/settings?tab=schedules` and `/music?tab=stats`.
- Regenerate the four WebP illustrations with `python3 ../../deployment/pulse-art.py` (Pillow, NumPy). The checked-in assets are sufficient for normal builds.
- After `bun run verify`, run `python3 ../../deployment/pulse-preview.py` and `python3 ../../deployment/test-pulse.py` in separate shells. The preview binds to localhost:5179 and uses read-only fixtures. Browser checks require Python Playwright and Chromium (`CHROME` can point to an existing executable).
