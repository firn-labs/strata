import { required } from '#lib/load.ts';
import { workflow, type RunStatus } from '#lib/workflow.ts';

const LIMIT = 50;

export async function load({ fetch, params, url, depends }) {
	depends('strata:runs');
	const status = (url.searchParams.get('status') || undefined) as RunStatus | undefined;
	const before = url.searchParams.get('before') || undefined;
	const [flow, runs] = await required(
		Promise.all([
			workflow.flow(params.id, fetch),
			workflow.runs(params.id, { status, before, limit: LIMIT }, fetch)
		])
	);
	return { flow, runs, status, more: runs.length === LIMIT };
}
