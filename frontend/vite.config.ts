import { cpSync } from 'node:fs';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vitest/config';
import adapter from '@sveltejs/adapter-node';
import { sveltekit } from '@sveltejs/kit/vite';

// What pdf.js loads while showing a PDF: decoders for scans, character maps,
// and stand-ins for fonts that a file does not bring along.
for (const part of ['cmaps', 'iccs', 'standard_fonts', 'wasm']) {
	cpSync(`node_modules/pdfjs-dist/${part}`, `static/pdfjs/${part}`, { recursive: true });
}

const server = process.env.STRATA_SERVER ?? 'http://localhost:8080';
const workflow = process.env.STRATA_WORKFLOW ?? 'http://localhost:8081';

export default defineConfig({
	server: {
		// In the compose stack, the proxy does this.
		proxy: {
			'/api': { target: server, rewrite: (path) => path.replace(/^\/api/, '') },
			'/workflow': { target: workflow, rewrite: (path) => path.replace(/^\/workflow/, '') }
		}
	},
	plugins: [
		tailwindcss(),
		sveltekit({
			compilerOptions: {
				// Force runes mode for the project, except for libraries. Can be removed in svelte 6.
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true
			},
			adapter: adapter(),
			// Documents are untrusted. Nothing but our own code may run.
			csp: {
				directives: {
					'default-src': ['self'],
					'script-src': ['self', 'wasm-unsafe-eval'],
					'style-src': ['self', 'unsafe-inline'],
					'img-src': ['self', 'blob:', 'data:'],
					// pdf.js turns the fonts inside a PDF into these.
					'font-src': ['self', 'data:', 'blob:'],
					'object-src': ['none'],
					'base-uri': ['none'],
					'form-action': ['self'],
					'frame-ancestors': ['none']
				}
			}
		})
	],
	test: {
		expect: { requireAssertions: true },
		projects: [
			{
				extends: './vite.config.ts',
				test: {
					name: 'server',
					environment: 'node',
					include: ['src/**/*.{test,spec}.{js,ts}'],
					exclude: ['src/**/*.svelte.{test,spec}.{js,ts}']
				}
			}
		]
	}
});
