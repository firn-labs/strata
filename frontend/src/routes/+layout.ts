import { i18n } from '#lib/i18n/index.svelte.ts';

// The browser talks to the API itself, with the user's cookie.
export const ssr = false;

export function load() {
	i18n.start();
}
