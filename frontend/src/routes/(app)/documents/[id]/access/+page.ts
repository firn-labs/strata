import { api } from '$lib/api';
import { required } from '$lib/load';

export async function load({ fetch, params, depends }) {
	depends('strata:access');
	return { document: await required(api.document(params.id, fetch)) };
}
