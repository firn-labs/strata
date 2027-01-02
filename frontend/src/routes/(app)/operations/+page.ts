import { error } from '@sveltejs/kit';
import { api } from '#lib/api.ts';
import { required } from '#lib/load.ts';
import { engineVersion } from '#lib/workflow.ts';

export async function load({ fetch, parent, depends }) {
	depends('strata:operations');
	const { me } = await parent();
	if (!me.administrator) error(403);
	const [state, textless, engine] = await Promise.all([
		required(api.operations(fetch)),
		required(api.textless(fetch)),
		// Strata works without the engine; the page says that it is missing.
		engineVersion(fetch).catch(() => null)
	]);
	return { state, textless, engine };
}
