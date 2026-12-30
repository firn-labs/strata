import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { api } from '#lib/api.ts';
import { required } from '#lib/load.ts';

export async function load({ fetch }) {
	const options = await required(api.signInOptions(fetch));
	if (!options.setup_required) redirect(307, resolve('sign-in'));
}
