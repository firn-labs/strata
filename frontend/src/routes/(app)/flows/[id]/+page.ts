import { api } from '#lib/api.ts';
import { required } from '#lib/load.ts';
import { workflow } from '#lib/workflow.ts';

export async function load({ fetch, params }) {
	const [flow, connections] = await required(
		Promise.all([workflow.flow(params.id, fetch), api.connections(fetch)])
	);
	return { flow, connections };
}
