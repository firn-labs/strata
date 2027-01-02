import { api } from '#lib/api.ts';
import { required } from '#lib/load.ts';
import { workflow } from '#lib/workflow.ts';

export async function load({ fetch, params, depends }) {
	depends('strata:tasks');
	const task = await required(workflow.task(params.id, fetch));
	const document = task.document
		? await api.document(task.document, fetch).catch(() => undefined)
		: undefined;
	return { task, document };
}
