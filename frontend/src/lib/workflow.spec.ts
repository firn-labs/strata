import { afterEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from './api';
import { workflow, type Flow } from './workflow';

function answer(status: number, body: unknown) {
	const send = vi.fn(async () => new Response(JSON.stringify(body), { status }));
	vi.stubGlobal('fetch', send);
	return send as unknown as { mock: { calls: [string, RequestInit][] } };
}

afterEach(() => vi.unstubAllGlobals());

describe('the workflow client', () => {
	it('talks to the engine, not to the server', async () => {
		const sent = answer(200, []);
		await workflow.runs('f', { status: 'failed', limit: 10 });
		expect(sent.mock.calls[0][0]).toBe('/workflow/flows/f/runs?status=failed&limit=10');
	});

	it('saves only what defines a flow', async () => {
		const flow: Flow = {
			id: 'f',
			name: 'Bills',
			owner: 'accounting',
			nodes: [{ id: 'start', kind: 'trigger', config: { source: 'manual' } }],
			edges: [],
			version: 3,
			enabled: true,
			responsible: 'nora',
			saved_by: 'nora',
			saved_at: '2027-01-01T00:00:00Z',
			level: 'edit'
		};
		const sent = answer(200, flow);
		await workflow.updateFlow('f', flow);
		const body = JSON.parse(sent.mock.calls[0][1].body as string);
		expect(Object.keys(body).sort()).toEqual(['edges', 'name', 'nodes', 'owner', 'version']);
	});

	it('passes on everything that is wrong with a flow', async () => {
		answer(422, { error: 'flow definition is invalid', problems: ['a', 'b'] });
		const error = await workflow.deleteFlow('f').catch((error) => error);
		expect(error).toBeInstanceOf(ApiError);
		expect(error.problems).toEqual(['a', 'b']);
	});
});
