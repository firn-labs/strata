import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { api } from '$lib/api';
import { required } from '$lib/load';

export async function load({ fetch, url }) {
	const options = await required(api.signInOptions(fetch));
	if (options.setup_required) redirect(307, resolve('/setup'));
	return { sso: options.sso, ssoFailed: url.searchParams.get('sso') === 'failed' };
}
