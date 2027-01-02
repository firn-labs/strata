import { required } from '#lib/load.ts';
import { workflow } from '#lib/workflow.ts';

export async function load({ fetch, depends }) {
	depends('strata:flows');
	return { flows: await required(workflow.flows(fetch)) };
}
