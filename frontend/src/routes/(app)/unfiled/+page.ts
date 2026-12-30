import { api } from '#lib/api.ts';
import { required } from '#lib/load.ts';

export async function load({ fetch, depends }) {
	depends('strata:documents');
	return { folderPath: null, documents: await required(api.documents(null, fetch)) };
}
