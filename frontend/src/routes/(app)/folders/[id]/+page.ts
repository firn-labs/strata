import { error } from '@sveltejs/kit';
import { api } from '#lib/api.ts';
import { required } from '#lib/load.ts';

export async function load({ fetch, params, parent, depends }) {
	depends('strata:documents');
	const { folders } = await parent();
	const folder = folders.find(({ id }) => id === params.id);
	if (!folder) error(404);
	const documents = folder.level ? await required(api.documents(folder.path, fetch)) : [];
	return { folder, folderPath: folder.path, documents };
}
