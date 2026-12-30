import { api } from '#lib/api.ts';
import { required } from '#lib/load.ts';

export async function load({ fetch, params, depends }) {
	depends('strata:access');
	return { document: await required(api.document(params.id, fetch)) };
}
