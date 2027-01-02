import { error } from '@sveltejs/kit';
import { api } from '#lib/api.ts';
import { required } from '#lib/load.ts';

export async function load({ fetch, parent, depends }) {
	depends('strata:connections');
	const { me } = await parent();
	if (!me.administrator) error(403);
	return { connections: await required(api.connections(fetch)) };
}
