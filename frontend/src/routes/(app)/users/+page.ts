import { api } from '#lib/api.ts';
import { required } from '#lib/load.ts';

export async function load({ fetch, depends }) {
	depends('strata:accounts');
	const [users, groups, options] = await required(
		Promise.all([api.users(fetch), api.groups(fetch), api.signInOptions(fetch)])
	);
	return { users, groups, sso: options.sso };
}
