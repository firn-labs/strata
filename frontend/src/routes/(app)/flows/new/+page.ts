import { api } from '#lib/api.ts';
import { required } from '#lib/load.ts';
import { fromTemplate, isTemplate } from '#lib/templates.ts';

export async function load({ fetch, parent, url }) {
	const wanted = url.searchParams.get('template');
	const [{ me, types }, connections] = await Promise.all([
		parent(),
		required(api.connections(fetch))
	]);
	return {
		connections,
		draft: fromTemplate(isTemplate(wanted) ? wanted : 'empty', me.user, types)
	};
}
