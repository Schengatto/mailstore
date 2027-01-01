# Content Security Policy

`app/src-tauri/tauri.conf.json` sets two policies under `app.security`:

- `csp`: `default-src 'self'; connect-src 'self' ipc: http://ipc.localhost`
- `devCsp`: the same plus `ws://127.0.0.1:5173` for the Vite HMR socket

Both were checked at runtime on Windows (WebView2, Tauri 2.12) in MAIL-53.

## Result

| Check                                | `pnpm tauri dev` (devUrl)      | release build (`tauri.localhost`)  |
| ------------------------------------ | ------------------------------ | ---------------------------------- |
| Window loads, `<main>` rendered      | yes                            | yes                                |
| CSP applied to the document          | **no**                         | yes (response header)              |
| CSP violation at load                | none (nothing enforced)        | none                               |
| `vault_status` over IPC              | resolves (`locked: true`)      | resolves (`locked: true`)          |
| Vite HMR websocket                   | connects (101)                 | not applicable                     |
| Stylesheet                           | injected `<style>`, applied    | `<link>` to a bundled file, applied |
| Inline script, remote `fetch`        | allowed                        | blocked                            |

`devCsp` is never enforced for a page served from `devUrl` on desktop: the document from
Vite has no `Content-Security-Policy` header and no meta tag, and an inline script, a
remote `fetch` and an injected `<style>` all run. Tauri adds the policy (with the hash of its
own inline script) to the response headers of the custom protocol only, so it applies to
release builds. The `devCsp` entry is kept because it is harmless and documents the origin
that dev needs if the behaviour changes; do not rely on it to catch violations.

Consequence: a CSP violation can only show up in a release build. Run the checks below on
`pnpm tauri build --no-bundle` before relying on a new resource type (inline styles, `data:`
images, new `connect-src` origins).

## Release policy as served

```text
connect-src 'self' ipc: http://ipc.localhost; script-src 'self' 'sha256-<tauri inline script>'; default-src 'self'
```

No `unsafe-eval`, no remote origin. Inline `<style>` and inline scripts are refused, so the UI
must ship its CSS as bundled files. The email viewer iframe needs `style-src` and
`img-src data:`: see MAIL-42.

## Repeat the check without a human

WebView2 exposes the DevTools protocol when started with a debugging port:

```bash
WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222 pnpm tauri dev
```

List pages at `http://127.0.0.1:9222/json`, open the `webSocketDebuggerUrl` of the page and:

1. enable `Runtime`, `Log` and `Network`, then `Page.reload`;
2. read `Log.entryAdded` for lines starting `Refused` or containing `violates the following
   Content Security Policy`;
3. evaluate `window.__TAURI_INTERNALS__.invoke('vault_status')`;
4. on a release build, read the `content-security-policy` header from
   `Network.responseReceived` of the document.

`App.tsx` renders an empty `<main />`, so to exercise styles import a throwaway stylesheet
in `main.tsx` without committing it. A page evaluated through the protocol is exempt from the
eval restriction, so do not use that probe to test `unsafe-eval`; read the header instead.
