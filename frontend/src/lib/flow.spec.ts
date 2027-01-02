import { describe, expect, it } from 'vitest';
import {
	asksForDocument,
	check,
	connect,
	create,
	edgeKey,
	fromEngine,
	gaps,
	inOrder,
	insert,
	kept,
	layout,
	mayConnect,
	NODE,
	remove,
	route,
	tidy,
	type Graph,
	type Known
} from './flow';

const known: Known = {
	folders: [{ id: '1', path: '/bills/2027', level: 'edit', doc_types: [] }],
	types: [{ name: 'Invoice', fields: [] }],
	directory: { users: [{ name: 'nora', display_name: 'Nora' }], groups: ['accounting'] },
	connections: [{ name: 'erp', url: 'https://erp.example' }]
};

/** Filed → large? → (ask →) move */
function bills(): Graph & { name: string } {
	return {
		name: 'Bills',
		nodes: [
			{ id: 'filed', kind: 'trigger', config: { source: 'filed' } },
			{
				id: 'large',
				kind: 'condition',
				config: { field: 'meta.amount', operator: 'greater_than', value: 1000 }
			},
			{ id: 'ask', kind: 'approval', config: { assignees: [{ user: 'nora' }] } },
			{ id: 'move', kind: 'step', config: { action: 'move', folder: '/bills' } }
		],
		edges: [
			{ from: 'filed', to: 'large' },
			{ from: 'large', to: 'ask', branch: 'true' },
			{ from: 'large', to: 'move', branch: 'false' },
			{ from: 'ask', to: 'move', branch: 'approved' }
		]
	};
}

describe('changing a flow', () => {
	it('puts a new step between two others', () => {
		const flow = bills();
		insert(flow, create('notify', []), 'large', 'false');
		expect(flow.edges).toContainEqual({ from: 'large', to: 'notify', branch: 'false' });
		expect(flow.edges).toContainEqual({ from: 'notify', to: 'move' });
		insert(flow, create('condition', []), 'filed', undefined);
		expect(flow.edges).toContainEqual({ from: 'filed', to: 'condition' });
		expect(flow.edges).toContainEqual({ from: 'condition', to: 'large', branch: 'true' });
		expect(flow.edges).toHaveLength(6);
	});

	it('closes the gap a step leaves, but does not guess after a decision', () => {
		const flow = bills();
		insert(flow, create('notify', []), 'ask', 'approved');
		remove(flow, 'notify');
		expect(flow.edges).toContainEqual({ from: 'ask', to: 'move', branch: 'approved' });
		remove(flow, 'ask');
		expect(flow.edges.filter(({ branch }) => branch === 'true')).toEqual([]);
		expect(flow.nodes.map(({ id }) => id)).toEqual(['filed', 'large', 'move']);
	});

	it('gives every new step a name of its own', () => {
		expect(create('change_status', ['change-status']).id).toBe('change-status-2');
	});

	it('allows circles only where somebody can end them', () => {
		const flow = bills();
		expect(mayConnect(flow, 'move', 'filed', undefined)).toBe(false);
		expect(mayConnect(flow, 'move', 'large', undefined)).toBe(false);
		expect(mayConnect(flow, 'move', 'move', undefined)).toBe(false);
		expect(mayConnect(flow, 'ask', 'large', 'rejected')).toBe(true);
		expect(mayConnect(flow, 'ask', 'move', 'approved')).toBe(false);
		connect(flow, 'move', 'large', undefined);
		expect(flow.edges).toHaveLength(4);
	});
});

describe('showing a flow', () => {
	it('tells it from the start, and forgets nothing', () => {
		const flow = bills();
		flow.nodes.unshift(create('notify', []));
		flow.nodes.reverse();
		expect(inOrder(flow).map(({ id }) => id)).toEqual(['filed', 'large', 'ask', 'move', 'notify']);
	});

	it('draws each step below all that lead to it, without overlaps', () => {
		const flow = bills();
		connect(flow, 'ask', 'large', 'rejected');
		insert(flow, create('notify', []), 'large', 'false');
		flow.nodes.push(create('trigger', []), create('call', []));
		const { places } = layout(flow);
		expect(places.size).toBe(7);
		const y = (id: string) => places.get(id)!.y;
		expect(y('filed')).toBeLessThan(y('large'));
		expect(y('large')).toBeLessThan(y('ask'));
		expect(y('ask')).toBeLessThan(y('move'));
		const all = [...places.values()];
		for (const a of all) {
			for (const b of all) {
				if (a === b) continue;
				const apart = Math.abs(a.x - b.x) >= NODE.width || Math.abs(a.y - b.y) >= NODE.height;
				expect(apart).toBe(true);
			}
		}
	});
});

describe('lines', () => {
	/** Every corner of a path, and where it starts and ends. */
	const corners = (path: string) =>
		[...path.matchAll(/(-?[\d.]+),(-?[\d.]+)/g)].map(([, x, y]) => [+x, +y]);

	it('lead past the nodes, not behind them', () => {
		const flow = bills();
		const { places, lanes } = layout(flow);
		const [from, to] = [places.get('large')!, places.get('move')!];
		const path = route(
			{ x: from.x + 210, y: from.y + NODE.height },
			{ x: to.x + NODE.width / 2, y: to.y },
			lanes.get(edgeKey({ from: 'large', to: 'move', branch: 'false' }))!
		);
		const ask = places.get('ask')!;
		for (const [x, y] of corners(path)) {
			const inside = x > ask.x && x < ask.x + NODE.width && y > ask.y && y < ask.y + NODE.height;
			expect(inside).toBe(false);
		}
		// It runs down next to the node on its way.
		expect(corners(path).some(([x]) => x > ask.x + NODE.width)).toBe(true);
	});

	it('back up run outside of everything', () => {
		const flow = bills();
		const back = { from: 'ask', to: 'large', branch: 'rejected' } as const;
		flow.edges.push(back);
		const { places, lanes } = layout(flow);
		const right = Math.max(...[...places.values()].map(({ x }) => x + NODE.width));
		expect(lanes.get(edgeKey(back))![0].x).toBeGreaterThan(right);
	});

	it('to different places do not run on top of each other', () => {
		const flow = bills();
		flow.nodes.push({ id: 'tell', kind: 'step', config: { action: 'notify', to: [], text: '' } });
		flow.edges.push({ from: 'ask', to: 'tell', branch: 'rejected' });
		const { lanes } = layout(flow);
		const moving = lanes.get(edgeKey({ from: 'large', to: 'move', branch: 'false' }))!;
		const telling = lanes.get(edgeKey({ from: 'ask', to: 'tell', branch: 'rejected' }))!;
		expect(moving.at(-1)!.y).not.toBe(telling.at(-1)!.y);
	});

	it('are straight where nothing is in between', () => {
		expect(route({ x: 5, y: 0 }, { x: 5, y: 56 }, [{ x: 5, y: 28 }])).toBe('M5,0L5,56');
	});
});

describe('finding mistakes', () => {
	const codes = (flow: Graph & { name: string }) =>
		check(flow, known).map(({ node, code }) => `${node ?? ''}:${code}`);

	it('has nothing to say about a sound flow', () => {
		expect(check(bills(), known)).toEqual([]);
	});

	it('finds what is missing in every new step', () => {
		for (const [what, expected] of [
			['approval', 'people'],
			['condition', 'field'],
			['move', 'folder'],
			['set_metadata', 'values'],
			['notify', 'people'],
			['call', 'connection']
		] as const) {
			const flow = bills();
			const node = create(what, []);
			insert(flow, node, 'filed', undefined);
			expect(codes(flow)).toContain(`${node.id}:${expected}`);
		}
	});

	it('finds people, folders, and steps that are out of reach', () => {
		const flow = bills();
		flow.nodes[2].config = { assignees: [{ group: 'nobody' }] };
		flow.nodes[3].config = { action: 'move', folder: '/other' };
		flow.nodes.push(create('change_status', []));
		expect(codes(flow)).toEqual([
			'ask:unknownPerson',
			'move:unknownFolder',
			'change-status:unreachable'
		]);
		expect(codes({ name: ' ', nodes: [], edges: [] })).toEqual([':name', ':noTrigger']);
	});

	it('knows which runs need a document', () => {
		const flow = bills();
		flow.nodes[0].config = { source: 'schedule', at: '07:30', time_zone: 'Europe/Berlin' };
		expect(codes(flow)).toEqual(['filed:noDocument']);
		flow.nodes[0].config = { ...flow.nodes[0].config, folder: '/bills' };
		expect(codes(flow)).toEqual([]);
		expect(asksForDocument(flow, 'filed')).toBe(true);
		expect(asksForDocument(flow, 'nothing')).toBe(false);
	});

	it('compares only numbers and dates by size', () => {
		const flow = bills();
		for (const [value, expected] of [
			['a lot', ['large:comparable']],
			['', ['large:value']],
			['2027-01-31', []]
		] as const) {
			flow.nodes[1].config = { field: 'meta.due', operator: 'at_most', value };
			expect(codes(flow)).toEqual(expected);
		}
	});

	it('checks gaps in texts', () => {
		expect(gaps('a {{ title }} b {{input.x}}')).toEqual(['title', 'input.x']);
		expect(gaps('{{title')).toBeNull();
		const flow = bills();
		flow.nodes[3].config = { action: 'set_metadata', values: { a: '{{amount}}' } };
		expect(codes(flow)).toEqual(['move:gap']);
	});

	it('puts what the engine says to the node it is about', () => {
		expect(fromEngine(['node "a \\"b\\"": too long', 'something else'])).toEqual([
			{ node: 'a "b"', code: 'server', text: 'too long' },
			{ code: 'server', text: 'something else' }
		]);
	});
});

describe('saving a flow', () => {
	it('leaves out what was left empty', () => {
		const [trigger, condition, approval, call] = tidy([
			{ id: 't', kind: 'trigger', config: { source: 'filed', folder: '', doc_type: 'Invoice' } },
			{ id: 'c', kind: 'condition', config: { field: 'title', operator: 'exists', value: 'x' } },
			{ id: 'a', kind: 'approval', config: { assignees: [{ user: 'a' }], escalate_to: [] } },
			{
				id: 's',
				kind: 'step',
				config: {
					action: 'call',
					connection: 'erp',
					method: 'get',
					body: { a: 1 },
					save: { x: 'y' }
				}
			}
		]);
		expect(trigger.config).toEqual({ source: 'filed', doc_type: 'Invoice' });
		expect(condition.config).toEqual({ field: 'title', operator: 'exists' });
		expect(approval.config).toEqual({ assignees: [{ user: 'a' }] });
		expect(call.config).not.toHaveProperty('body');
		expect(kept({ nodes: [call], edges: [] })).toEqual(['x']);
	});
});
