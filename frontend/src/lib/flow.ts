/** Building a flow: the graph behind the editor, without anything to look at. */

import type { Connection, Directory, DocumentType, Folder } from './api';
import { isWithin } from './folders';
import type { FlowEdge, FlowNode, NodeKind, Somebody, StepConfig } from './workflow';

export type Branch = NonNullable<FlowEdge['branch']>;
export type Exit = Branch | undefined;

export interface Graph {
	nodes: FlowNode[];
	edges: FlowEdge[];
}

/** A flow while it is being edited. */
export interface FlowDraft extends Graph {
	name: string;
}

/** What can be added to a flow. */
export type NewNode = 'trigger' | StepConfig['action'] | 'condition' | 'approval';

/** In the order they are offered. */
export const STEPS: Exclude<NewNode, 'trigger'>[] = [
	'approval',
	'condition',
	'move',
	'set_metadata',
	'change_status',
	'notify',
	'call'
];

const EXITS: Record<NodeKind, Exit[]> = {
	trigger: [undefined],
	step: [undefined],
	condition: ['true', 'false'],
	approval: ['approved', 'rejected']
};

export const exits = (node: FlowNode): Exit[] => EXITS[node.kind];

/** A new node, with settings that are still to be completed. */
export function create(what: NewNode, taken: string[]): FlowNode {
	const id = freeId(what.replace('_', '-'), taken);
	switch (what) {
		case 'trigger':
			return { id, kind: 'trigger', config: { source: 'status_changed', to: 'in_use' } };
		case 'condition':
			return { id, kind: 'condition', config: { field: '', operator: 'equals', value: '' } };
		case 'approval':
			return { id, kind: 'approval', config: { assignees: [] } };
		case 'move':
			return { id, kind: 'step', config: { action: what, folder: '' } };
		case 'set_metadata':
			return { id, kind: 'step', config: { action: what, values: { '': '' } } };
		case 'change_status':
			return { id, kind: 'step', config: { action: what, to: 'in_use' } };
		case 'notify':
			return { id, kind: 'step', config: { action: what, to: [], text: '' } };
		case 'call':
			return { id, kind: 'step', config: { action: what, connection: '', method: 'get' } };
	}
}

function freeId(name: string, taken: string[]): string {
	for (let n = 1; ; n++) {
		const id = n === 1 ? name : `${name}-${n}`;
		if (!taken.includes(id)) return id;
	}
}

/** What follows `node` if it ends with `exit`. */
export function after({ edges }: Graph, node: string, exit: Exit): string[] {
	return edges.filter((edge) => edge.from === node && edge.branch === exit).map(({ to }) => to);
}

function edge(from: string, to: string, branch: Exit): FlowEdge {
	return branch ? { from, to, branch } : { from, to };
}

/** Put `node` between `from` and what followed it so far. */
export function insert(graph: Graph, node: FlowNode, from: string, exit: Exit) {
	const [onward] = exits(node);
	for (const edge of graph.edges) {
		if (edge.from !== from || edge.branch !== exit) continue;
		edge.from = node.id;
		if (onward) edge.branch = onward;
		else delete edge.branch;
	}
	graph.nodes.push(node);
	graph.edges.push(edge(from, node.id, exit));
}

/** Take a node out. What led to a simple step then leads to what followed it. */
export function remove(graph: Graph, id: string) {
	const node = graph.nodes.find((node) => node.id === id);
	const into = graph.edges.filter((edge) => edge.to === id && edge.from !== id);
	const next = node?.kind === 'step' ? after(graph, id, undefined) : [];
	graph.nodes = graph.nodes.filter((node) => node.id !== id);
	graph.edges = graph.edges.filter((edge) => edge.from !== id && edge.to !== id);
	for (const { from, branch } of into) {
		for (const to of next) {
			if (mayConnect(graph, from, to, branch)) graph.edges.push(edge(from, to, branch));
		}
	}
}

export function connect(graph: Graph, from: string, to: string, exit: Exit) {
	if (mayConnect(graph, from, to, exit)) graph.edges.push(edge(from, to, exit));
}

export function disconnect(graph: Graph, from: string, to: string, exit: Exit) {
	graph.edges = graph.edges.filter(
		(edge) => !(edge.from === from && edge.to === to && edge.branch === exit)
	);
}

/** Nothing leads to a trigger, and no circle may go round without an approval. */
export function mayConnect(graph: Graph, from: string, to: string, exit: Exit): boolean {
	const kind = (id: string) => graph.nodes.find((node) => node.id === id)?.kind;
	const [start, end] = [kind(from), kind(to)];
	if (!start || !end || end === 'trigger' || after(graph, from, exit).includes(to)) return false;
	if (start === 'approval' || end === 'approval') return true;
	return !reach(graph, [to], (id) => kind(id) !== 'approval').has(from);
}

/** Everything that can be reached from `start`, itself included. */
function reach(graph: Graph, start: string[], through = (id: string) => id !== ''): Set<string> {
	const seen = new Set<string>();
	const open = [...start];
	while (open.length) {
		const id = open.pop()!;
		if (seen.has(id) || !through(id)) continue;
		seen.add(id);
		open.push(...graph.edges.filter((edge) => edge.from === id).map(({ to }) => to));
	}
	return seen;
}

/** The nodes in the order somebody would tell them, those without a way in last. */
export function inOrder(graph: Graph): FlowNode[] {
	const nodes = new Map(graph.nodes.map((node) => [node.id, node]));
	const order = new Set<FlowNode>();
	const visit = (id: string) => {
		const node = nodes.get(id);
		if (!node || order.has(node)) return;
		order.add(node);
		for (const exit of exits(node)) after(graph, id, exit).forEach(visit);
	};
	const rest = graph.nodes.filter(({ kind }) => kind !== 'trigger');
	const entered = new Set(graph.edges.map(({ to }) => to));
	graph.nodes.filter(({ kind }) => kind === 'trigger').forEach(({ id }) => visit(id));
	rest.filter(({ id }) => !entered.has(id)).forEach(({ id }) => visit(id));
	rest.forEach(({ id }) => visit(id));
	return [...order];
}

export const NODE = { width: 280, height: 128 };
const GAP = { x: 40, y: 56 };
/** What a line needs to get past a row. */
const LANE = 8;

interface Point {
	x: number;
	y: number;
}

export interface Layout {
	/** The upper left corner of each node. */
	places: Map<string, Point>;
	/** Where each line turns, and where it goes on from there, by `edgeKey`. */
	lanes: Map<string, Point[]>;
}

export const edgeKey = ({ from, to, branch }: FlowEdge): string =>
	JSON.stringify([from, to, branch ?? null]);

/**
 * Where to draw each node: every one below all that lead to it, as far as
 * possible underneath them. Nobody has to tidy up, and it looks the same for
 * everybody. Lines lead past the nodes, never behind them.
 */
export function layout(graph: Graph): Layout {
	const order = inOrder(graph);
	// Ways back up, as after a rejection, do not push anything down.
	const down: FlowEdge[] = [];
	const state = new Map<string, 'open' | 'done'>();
	const walk = (id: string) => {
		state.set(id, 'open');
		for (const edge of graph.edges.filter(({ from }) => from === id)) {
			if (state.get(edge.to) === 'open') continue;
			down.push(edge);
			if (!state.has(edge.to)) walk(edge.to);
		}
		state.set(id, 'done');
	};
	for (const { id } of order) if (!state.has(id)) walk(id);

	const row = new Map(order.map(({ id }) => [id, 0]));
	for (let moved = true; moved;) {
		moved = false;
		for (const { from, to } of down) {
			if (row.get(to)! > row.get(from)!) continue;
			row.set(to, row.get(from)! + 1);
			moved = true;
		}
	}

	const top = (at: number) => at * (NODE.height + GAP.y);
	const last = Math.max(0, ...row.values());
	/** The center of every node and of every line on its way past a row. */
	const center = new Map<string, number>();
	const passing = (edge: FlowEdge, at: number) => `${at} ${edgeKey(edge)}`;
	for (let at = 0; at <= last; at++) {
		/** Where a line comes from, seen from this row. */
		const origin = (edge: FlowEdge) => {
			const before = center.get(passing(edge, at - 1));
			if (before !== undefined) return before;
			const { from, branch } = edge;
			const side = branch === 'true' || branch === 'approved' ? -1 : branch ? 1 : 0;
			return center.get(from)! + (side * (NODE.width + GAP.x)) / 2;
		};
		const nodes = order
			.filter(({ id }) => row.get(id) === at)
			.map(({ id }, i) => {
				const above = down.filter(({ to }) => to === id).map(origin);
				const x = above.length
					? above.reduce((sum, place) => sum + place, 0) / above.length
					: i * (NODE.width + GAP.x);
				return { id, x, width: NODE.width };
			});
		const lines = down
			.filter(({ from, to }) => row.get(from)! < at && row.get(to)! > at)
			.map((edge) => ({ id: passing(edge, at), x: origin(edge), width: LANE }));
		const here = [...nodes, ...lines].sort((a, b) => a.x - b.x);
		const wanted = here.reduce((sum, { x }) => sum + x, 0);
		for (let i = 1; i < here.length; i++) {
			const apart = (here[i - 1].width + here[i].width) / 2 + GAP.x;
			here[i].x = Math.max(here[i].x, here[i - 1].x + apart);
		}
		// Making room should not push everything to one side.
		const shift = (here.reduce((sum, { x }) => sum + x, 0) - wanted) / (here.length || 1);
		for (const { id, x } of here) center.set(id, x - shift);
	}

	/** Lines to different places run at different heights, to be told apart. */
	const tracks = new Map<number, string[]>();
	const turn = (at: number, place: string) => {
		const track = tracks.get(at) ?? [];
		tracks.set(at, track);
		if (!track.includes(place)) track.push(place);
		return () => {
			const apart = Math.min(9, GAP.y / 2 / track.length);
			return top(at) - GAP.y / 2 + (track.indexOf(place) - (track.length - 1) / 2) * apart;
		};
	};
	const ways = new Map<string, { x: number; y: () => number }[]>();
	let outside = Math.max(0, ...center.values()) + NODE.width / 2;
	for (const edge of graph.edges) {
		const [from, to] = [row.get(edge.from)!, row.get(edge.to)!];
		const way = [];
		if (down.includes(edge)) {
			for (let at = from + 1; at < to; at++) {
				const id = passing(edge, at);
				way.push({ x: center.get(id)!, y: turn(at, id) });
			}
		} else {
			// Back up, past everything.
			outside += GAP.x;
			way.push({ x: outside, y: turn(from + 1, edgeKey(edge)) });
		}
		way.push({ x: center.get(edge.to)!, y: turn(to, edge.to) });
		ways.set(edgeKey(edge), way);
	}
	const lanes = new Map(
		[...ways].map(([key, way]) => [key, way.map(({ x, y }) => ({ x, y: y() }))])
	);
	const places = new Map(
		order.map(({ id }) => [id, { x: center.get(id)! - NODE.width / 2, y: top(row.get(id)!) }])
	);
	return { places, lanes };
}

/** An SVG path with round corners that only runs up, down, and sideways. */
export function route(from: Point, to: Point, lane: Point[]): string {
	const points = [from];
	for (const { x, y } of lane) {
		points.push({ x: points.at(-1)!.x, y }, { x, y });
	}
	// Where the line really ends, should that differ a little.
	points.at(-1)!.x = to.x;
	points.push(to);
	const corners = points.filter((point, i) => {
		const [before, after] = [points[i - 1], points[i + 1]];
		if (!before || !after) return true;
		const straight =
			(before.x === point.x && point.x === after.x) ||
			(before.y === point.y && point.y === after.y);
		return !straight;
	});
	let path = `M${from.x},${from.y}`;
	for (let i = 1; i < corners.length - 1; i++) {
		const corner = corners[i];
		const towards = (other: Point) => {
			const length = Math.hypot(other.x - corner.x, other.y - corner.y);
			const part = length && Math.min(8, length / 2) / length;
			const x = corner.x + (other.x - corner.x) * part;
			return `${x},${corner.y + (other.y - corner.y) * part}`;
		};
		path += `L${towards(corners[i - 1])}Q${corner.x},${corner.y} ${towards(corners[i + 1])}`;
	}
	return `${path}L${to.x},${to.y}`;
}

/** Besides details, what a flow can look at in a document. */
export const FIELDS = ['title', 'owner', 'doc_type', 'folder', 'status'] as const;

const isField = (name: string) => /^(title|owner|doc_type|team|folder|status|meta\..+)$/.test(name);

/** The names in `{{…}}`; `null` if one is not closed. */
export function gaps(text: string): string[] | null {
	const names = [...text.matchAll(/\{\{(.*?)\}\}/gs)].map(([, name]) => name.trim());
	return text.replace(/\{\{.*?\}\}/gs, '').includes('{{') ? null : names;
}

export function texts(value: unknown): string[] {
	if (typeof value === 'string') return [value];
	return value && typeof value === 'object' ? Object.values(value).flatMap(texts) : [];
}

function texted({ config }: FlowNode): string[] {
	if (!('action' in config)) return [];
	if (config.action === 'set_metadata') return texts(config.values);
	return config.action === 'call' ? [...texts(config.path), ...texts(config.body)] : [];
}

/** Whether this can only be done in a run about a document. */
function needsDocument(node: FlowNode): boolean {
	const { config } = node;
	if ('operator' in config) return config.field !== undefined;
	if ('action' in config && !['notify', 'call'].includes(config.action)) return true;
	return texted(node).some((text) => gaps(text)?.some((n) => isField(n) || n === 'document'));
}

/** Whether what starts with `trigger` only works for a document. */
export function asksForDocument(graph: Graph, trigger: string): boolean {
	const reached = reach(graph, [trigger]);
	return graph.nodes.some((node) => reached.has(node.id) && needsDocument(node));
}

/** Whether there is a way to start it other than waiting. */
export const startsByHand = ({ nodes }: Pick<Graph, 'nodes'>): boolean =>
	nodes.some(({ kind, config }) => kind === 'trigger' && isManual(config));

/** Flows that were not made here may leave out the default. */
export const isManual = (config: FlowNode['config']): boolean =>
	(('source' in config && config.source) || 'manual') === 'manual';

/** The values that calls keep for the steps after them. */
export function kept({ nodes }: Graph): string[] {
	const names = nodes.flatMap(({ config }) =>
		'action' in config && config.action === 'call' ? Object.keys(config.save ?? {}) : []
	);
	return [...new Set(names.filter(Boolean))];
}

/** What there is to choose from. */
export interface Known {
	folders: Folder[];
	types: DocumentType[];
	directory: Directory;
	connections: Connection[];
}

export type ProblemCode =
	| 'name'
	| 'noTrigger'
	| 'time'
	| 'folder'
	| 'values'
	| 'people'
	| 'text'
	| 'connection'
	| 'path'
	| 'keep'
	| 'keyless'
	| 'field'
	| 'value'
	| 'comparable'
	| 'gap'
	| 'unknownFolder'
	| 'unknownType'
	| 'unknownPerson'
	| 'unreachable'
	| 'noStep'
	| 'noDocument';

export interface Problem {
	/** The node it belongs to, unless it is about the whole flow. */
	node?: string;
	code: ProblemCode | 'server';
	/** Does not keep the flow from being saved. */
	warning?: boolean;
	/** What the engine said. */
	text?: string;
}

const isComparable = (value: unknown) =>
	/^(-?\d+(\.\d+)?|\d{4}-\d\d-\d\d)$/.test(String(value ?? ''));

/** What has to be corrected before the engine takes the flow, and what looks wrong. */
export function check(graph: FlowDraft, known: Known): Problem[] {
	const problems: Problem[] = [];
	if (!graph.name.trim()) problems.push({ code: 'name' });
	const triggers = graph.nodes.filter(({ kind }) => kind === 'trigger');
	if (!triggers.length) problems.push({ code: 'noTrigger' });
	const reached = reach(
		graph,
		triggers.map(({ id }) => id)
	);
	for (const node of inOrder(graph)) {
		const add = (code: ProblemCode, warning = false) =>
			problems.push(warning ? { node: node.id, code, warning } : { node: node.id, code });
		const people = (list: Somebody[]) => {
			const { users, groups } = known.directory;
			const exists = (who: Somebody) =>
				'user' in who ? users.some(({ name }) => name === who.user) : groups.includes(who.group);
			if (!list.every(exists)) add('unknownPerson');
		};
		const folder = (path: string | undefined) => {
			// The top of the tree may be out of sight while what is below is not.
			if (path && !known.folders.some((f) => isWithin(f.path, path))) add('unknownFolder', true);
		};
		const type = (name: string | undefined) => {
			if (name && !known.types.some((type) => type.name === name)) add('unknownType', true);
		};
		const { config } = node;
		if ('source' in config) {
			if (config.source !== 'manual') folder(config.folder);
			if (config.source === 'schedule' && !/^\d\d:\d\d$/.test(config.at)) add('time');
			if (config.source === 'filed' || config.source === 'status_changed') type(config.doc_type);
			const about = config.source !== 'schedule' || config.folder || config.filter;
			if (!about && asksForDocument(graph, node.id)) add('noDocument', true);
			if (!after(graph, node.id, undefined).length) add('noStep', true);
		} else if ('action' in config) {
			if (config.action === 'move') {
				if (config.folder) folder(config.folder);
				else add('folder');
			}
			if (config.action === 'set_metadata') {
				const names = Object.keys(config.values);
				if (!names.length || names.some((name) => !name.trim())) add('values');
			}
			if (config.action === 'notify') {
				if (config.to.length) people(config.to);
				else add('people');
				if (!config.text.trim()) add('text');
			}
			if (config.action === 'call') {
				if (!known.connections.some(({ name }) => name === config.connection)) add('connection');
				if (config.path && !/^[/?]/.test(config.path)) add('path');
				if (Object.hasOwn(Object(config.body), '')) add('keyless');
				const places = Object.entries(config.save ?? {});
				const fine = places.every(
					([name, place]) => /^[\p{L}\p{N}_-]+$/u.test(name) && place.split('.').every(Boolean)
				);
				if (!fine) add('keep');
			}
		} else if ('operator' in config) {
			if (!(config.field || config.input)) add('field');
			else if (config.operator !== 'exists') {
				if (config.value === undefined || config.value === '') add('value');
				else if (!/equals$/.test(config.operator) && !isComparable(config.value)) {
					add('comparable');
				}
			}
		} else {
			if (config.assignees.length) people([...config.assignees, ...(config.escalate_to ?? [])]);
			else add('people');
		}
		const sound = (name: string) => name === 'document' || isField(name) || /^input\../.test(name);
		if (!texted(node).every((text) => gaps(text)?.every(sound))) add('gap');
		if (!reached.has(node.id)) add('unreachable', true);
	}
	return problems;
}

/** What the engine found wrong, at the node it mentions. */
export function fromEngine(problems: string[]): Problem[] {
	return problems.map((text) => {
		const [, name, detail] = /^node ("(?:[^"\\]|\\.)*"): (.*)$/s.exec(text) ?? [];
		return name
			? { node: JSON.parse(name) as string, code: 'server', text: detail }
			: { code: 'server', text };
	});
}

/** The nodes without settings that were left empty. */
export function tidy(nodes: FlowNode[]): FlowNode[] {
	const meaningful = ([, value]: [string, unknown]) =>
		value !== undefined && value !== '' && !(Array.isArray(value) && !value.length);
	return nodes.map((node) => {
		const entries = Object.entries(node.config).filter(meaningful);
		const config = Object.fromEntries(entries) as Record<string, unknown>;
		if (config.operator === 'exists') delete config.value;
		if (config.due_days === undefined) delete config.escalate_to;
		if (config.method === 'get') delete config.body;
		return { ...node, config } as unknown as FlowNode;
	});
}
