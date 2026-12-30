import { api } from '#lib/api.ts';
import { required } from '#lib/load.ts';

export async function load({ fetch, params, depends }) {
	depends('strata:documents');
	const [document, versions] = await required(
		Promise.all([api.document(params.id, fetch), api.versions(params.id, fetch)])
	);
	return { document, versions };
}
