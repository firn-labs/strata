import { api } from '#lib/api.ts';
import { required } from '#lib/load.ts';
import { workflow } from '#lib/workflow.ts';

export async function load({ fetch, params, depends }) {
	depends('strata:run');
	const run = await required(workflow.run(params.id, fetch));
	const [flow, document] = await Promise.all([
		required(workflow.flow(run.flow, fetch)),
		// It may have been deleted since.
		run.document ? api.document(run.document, fetch).catch(() => undefined) : undefined
	]);
	return { run, flow, document };
}
