import { error } from '@sveltejs/kit';

export async function load({ parent }) {
	const { me } = await parent();
	if (!me.administrator) error(403);
}
