import { api } from '$lib/api';
import { required } from '$lib/load';

export async function load({ fetch, depends }) {
	depends('strata:accounts');
	const [users, groups, options] = await required(
		Promise.all([api.users(fetch), api.groups(fetch), api.signInOptions(fetch)])
	);
	return { users, groups, sso: options.sso };
}
