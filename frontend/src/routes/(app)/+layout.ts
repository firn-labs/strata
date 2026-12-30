import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { api, ApiError, setUploadLimit } from '#lib/api.ts';
import { required } from '#lib/load.ts';

export async function load({ fetch, depends, url }) {
	depends('strata:folders');
	const options = await required(api.signInOptions(fetch));
	if (options.setup_required) redirect(307, resolve('setup'));
	setUploadLimit(options.max_upload_bytes);
	const me = await required(
		api.me(fetch).catch((error) => {
			if (!(error instanceof ApiError && error.status === 401)) throw error;

			redirect(307, `${resolve('sign-in')}?next=${encodeURIComponent(url.pathname + url.search)}`);
		})
	);

	const [folders, directory, types] = await required(
		Promise.all([api.folders(fetch), api.directory(fetch), api.types(fetch)])
	);
	const names = new Map(directory.users.map((user) => [user.name, user.display_name]));
	return { me, folders, directory, types, nameOf: (user: string) => names.get(user) ?? user };
}
