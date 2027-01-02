import { api } from '#lib/api.ts';
import { required } from '#lib/load.ts';
import { workflow } from '#lib/workflow.ts';

export async function load({ fetch, depends }) {
	depends('strata:tasks');
	const tasks = await required(workflow.tasks(fetch));
	const ids = [...new Set(tasks.flatMap(({ document }) => document ?? []))];
	// Being asked does not mean being allowed to see the document.
	const documents = await Promise.all(ids.map((id) => api.document(id, fetch).catch(() => null)));
	const titles = new Map(documents.flatMap((doc) => (doc ? [[doc.id, doc.title] as const] : [])));
	return { tasks, titles };
}
