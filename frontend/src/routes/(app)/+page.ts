import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { buildTree, flatten } from '#lib/folders.ts';
import { i18n } from '#lib/i18n/index.svelte.ts';

export async function load({ parent }) {
	const { folders } = await parent();
	const first = flatten(buildTree(folders, i18n.locale)).find((folder) => folder.level !== null);
	if (first) redirect(307, resolve('/(app)/folders/[id]', { id: first.id }));
}
