# Strata frontend

The web interface: SvelteKit, Svelte 5, Tailwind v4, TypeScript.

```bash
npm install
npm run dev       # http://localhost:5173, needs a running server
npm run lint && npm run check && npm run test:unit -- --run
```

Requests to `/api` are passed on to `http://localhost:8080`, or to wherever
`STRATA_SERVER` points. In the compose stack, the proxy does this.

- `src/lib/api.ts`: typed access to the server's API
- `src/lib/i18n/`: all texts, in English and German
- `src/lib/components/`: dialogs, folder tree, filing, preview
- `src/routes/(app)/`: the pages behind the sign-in

Vite copies what pdf.js needs at run time to `static/pdfjs/`, which is not
committed.
