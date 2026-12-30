import { api } from '$lib/api';
import { required } from '$lib/load';

export async function load({ fetch, depends }) {
	depends('strata:documents');
	return { folderPath: null, documents: await required(api.documents(null, fetch)) };
}
