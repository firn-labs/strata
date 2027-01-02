import { error, redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { api, ApiError } from '#lib/api.ts';
import { required } from '#lib/load.ts';
import { isGuideStep } from '#lib/setup.ts';

export async function load({ fetch, params }) {
	const { step } = params;
	if (!isGuideStep(step)) error(404);
	const options = await required(api.signInOptions(fetch));
	if (options.setup_required) redirect(307, resolve('setup'));
	const me = await required(
		api.me(fetch).catch((failure) => {
			if (!(failure instanceof ApiError && failure.status === 401)) throw failure;
			redirect(307, `${resolve('sign-in')}?next=${encodeURIComponent(`/setup/${step}`)}`);
		})
	);
	if (!me.administrator) error(403);
	const [folders, directory, types] = await required(
		Promise.all([api.folders(fetch), api.directory(fetch), api.types(fetch)])
	);
	return { step, me, folders, directory, types };
}
