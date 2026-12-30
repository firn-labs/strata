import { api } from '#lib/api.ts';
import { required } from '#lib/load.ts';
import { toCriteria } from '#lib/search.ts';

const PAGE = 25;

export async function load({ fetch, url, parent, depends }) {
	depends('strata:documents');
	const { types } = await parent();
	const criteria = toCriteria(url.searchParams, types);
	const page = Math.max(1, Math.trunc(Number(url.searchParams.get('page'))) || 1);
	if (!Object.values(criteria).some(Boolean)) return { page, found: null };

	const [{ total, hits }, years] = await required(
		Promise.all([
			api.search({ ...criteria, limit: PAGE, offset: (page - 1) * PAGE }, fetch),
			api.years(criteria, fetch)
		])
	);
	return { page, found: { total, hits, years, pages: Math.ceil(total / PAGE) } };
}
