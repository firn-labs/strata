import { api } from '#lib/api.ts';
import { required } from '#lib/load.ts';

const LIMIT = 50;

export async function load({ fetch, depends, url }) {
	depends('strata:notifications');
	const before = Number(url.searchParams.get('before')) || undefined;
	const { notifications } = await required(api.notifications({ limit: LIMIT, before }, fetch));
	return { notifications, more: notifications.length === LIMIT };
}
