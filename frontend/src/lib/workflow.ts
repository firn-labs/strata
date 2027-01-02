/** Typed access to the workflow engine's API; see docs/workflow-api.md. */

import { connect, query, type Fetch, type Status, type Trustee } from './api';

export type Weekday =
	'monday' | 'tuesday' | 'wednesday' | 'thursday' | 'friday' | 'saturday' | 'sunday';

/** What starts a flow. */
export type TriggerConfig =
	| { source: 'manual' }
	| { source: 'filed'; folder?: string; subfolders?: boolean; doc_type?: string }
	| {
			source: 'status_changed';
			from?: Status;
			to?: Status;
			folder?: string;
			subfolders?: boolean;
			doc_type?: string;
	  }
	| {
			source: 'schedule';
			/** `07:30` */
			at: string;
			/** Such as `Europe/Berlin`. */
			time_zone: string;
			/** Either these or `month_days`; neither means every day. */
			weekdays?: Weekday[];
			month_days?: number[];
			/** With one of these, a run starts for every document that fits. */
			folder?: string;
			filter?: string;
	  };

export type StepConfig =
	/** `null` removes a detail. */
	| { action: 'set_metadata'; values: Record<string, string | null> }
	| { action: 'move'; folder: string }
	| { action: 'change_status'; to: Exclude<Status, 'draft'>; comment?: string }
	| { action: 'notify'; to: Somebody[]; text: string }
	| {
			action: 'call';
			/** The name of one. */
			connection: string;
			method: CallMethod;
			/** Continues the connection's address. */
			path?: string;
			/** JSON. Texts in it, and the path, may have gaps such as `{{meta.amount}}`. */
			body?: unknown;
			/** What to keep: its name as an input, and where it is in the answer. */
			save?: Record<string, string>;
	  };

export type CallMethod = 'get' | 'post' | 'put' | 'patch' | 'delete';
export type Somebody = Exclude<Trustee, 'anyone'>;

export type Operator =
	'equals' | 'not_equals' | 'greater_than' | 'at_least' | 'less_than' | 'at_most' | 'exists';

export type ConditionConfig = {
	operator: Operator;
	/** Not needed for `exists`. */
	value?: string | number | boolean;
} /** `title`, `owner`, `doc_type`, `team`, `folder`, `status`, or `meta.<key>`. */ & (
	{ field: string; input?: never } | { input: string; field?: never }
);

export interface ApprovalConfig {
	assignees: Somebody[];
	instructions?: string;
	due_days?: number;
	/** May decide as well once the task is overdue. Needs `due_days`. */
	escalate_to?: Somebody[];
}

export type FlowNode = { id: string } & (
	| { kind: 'trigger'; config: TriggerConfig }
	| { kind: 'step'; config: StepConfig }
	| { kind: 'condition'; config: ConditionConfig }
	| { kind: 'approval'; config: ApprovalConfig }
);

export type NodeKind = FlowNode['kind'];
export type Decision = 'approved' | 'rejected';

export interface FlowEdge {
	from: string;
	to: string;
	/** Which outcome of a condition or approval leads here. */
	branch?: 'true' | 'false' | Decision;
}

export interface FlowDefinition {
	id: string;
	name: string;
	/** The team it belongs to. Says nothing about rights. */
	owner: string;
	nodes: FlowNode[];
	edges: FlowEdge[];
}

export type FlowLevel = 'run' | 'edit';
export type FlowAccess = Record<FlowLevel, Trustee[]>;

export interface Flow extends FlowDefinition {
	version: number;
	enabled: boolean;
	/** Whose rights it uses; `null` until somebody takes it on. */
	responsible: string | null;
	saved_by: string;
	saved_at: string;
	/** What the caller may do with it. */
	level: FlowLevel;
	/** Only for those who may edit. */
	access?: FlowAccess;
	/** Why a trigger last did not start anything. */
	trigger_problem?: { at: string; reason: string };
	/** What has to be corrected before it can be switched on. */
	problems?: string[];
}

export interface FlowVersion {
	version: number;
	responsible: string | null;
	saved_by: string;
	saved_at: string;
}

export type RunStatus = 'running' | 'waiting' | 'completed' | 'failed' | 'canceled';

export interface RunSummary {
	id: string;
	flow: string;
	version: number;
	responsible: string | null;
	/** `null`: a schedule. */
	triggered_by: string | null;
	trigger_node: string;
	status: RunStatus;
	error?: string;
	started_at: string;
	finished_at: string | null;
	/** How many steps it has taken. */
	steps: number;
}

export type StepOutcome =
	| { result: 'triggered' }
	| { result: 'executed'; detail?: string }
	| { result: 'decided'; branch: 'true' | 'false'; reason: string; actual?: unknown }
	| { result: 'answered'; branch: Decision; by: string; comment?: string }
	| { result: 'failed'; error: string };

export interface RunStep {
	seq: number;
	node: string;
	kind: NodeKind;
	config: unknown;
	outcome: StepOutcome;
	started_at: string;
	finished_at: string;
}

export interface Run extends RunSummary {
	/** We may not view the document, so what the log says about it is left out. */
	withheld: boolean;
	document: string | null;
	input: unknown;
	/** Attempts at the next step that failed so far. */
	attempts: number;
	last_error: string | null;
	next_at: string | null;
	/** Who may decide, while it waits for an approval. */
	waiting_for: Trustee[];
	trace: RunStep[];
}

export interface Task {
	id: string;
	run: string;
	flow: string;
	flow_name: string;
	node: string;
	document: string | null;
	instructions: string;
	assignees: Trustee[];
	escalate_to: Trustee[];
	created_at: string;
	due_at: string | null;
	overdue: boolean;
	decision: Decision | null;
	decided_by: string | null;
	decided_at: string | null;
	comment: string | null;
	/** Without a decision if the run was canceled. */
	closed_at: string | null;
}

export interface FlowExport {
	format: 'strata-flows';
	version: number;
	flows: FlowDefinition[];
}

export interface ImportReport {
	imported: string[];
	replaced: string[];
	skipped: string[];
	/** By flow. */
	problems: Record<string, string[]>;
}

const { get, send } = connect('/workflow');

export const workflow = {
	flows: (fetch?: Fetch) => get<Flow[]>('/flows', fetch),
	flow: (id: string, fetch?: Fetch) => get<Flow>(`/flows/${id}`, fetch),
	createFlow: (
		flow: Pick<FlowDefinition, 'name' | 'nodes' | 'edges'> & {
			owner?: string;
			/** Default: only we may edit it. */
			access?: FlowAccess;
			enabled?: boolean;
		}
	) => send<Flow>('POST', '/flows', flow),
	/** 409 if somebody saved another version since `version`. */
	updateFlow: (id: string, flow: Pick<Flow, 'version' | 'name' | 'owner' | 'nodes' | 'edges'>) => {
		const { version, name, owner, nodes, edges } = flow;
		return send<Flow>('PUT', `/flows/${id}`, { version, name, owner, nodes, edges });
	},
	deleteFlow: (id: string) => send<void>('DELETE', `/flows/${id}`),
	setFlowAccess: (id: string, access: FlowAccess) =>
		send<Flow>('PUT', `/flows/${id}/access`, access),
	setFlowEnabled: (id: string, enabled: boolean) =>
		send<Flow>('PUT', `/flows/${id}/enabled`, enabled),
	/** From now on, the flow uses our rights. */
	takeOverFlow: (id: string) => send<Flow>('PUT', `/flows/${id}/responsible`),
	versions: (id: string, fetch?: Fetch) => get<FlowVersion[]>(`/flows/${id}/versions`, fetch),
	version: (id: string, version: number, fetch?: Fetch) =>
		get<FlowDefinition>(`/flows/${id}/versions/${version}`, fetch),

	exportFlows: (id?: string) =>
		get<FlowExport>(id === undefined ? '/flows/export' : `/flows/${id}/export`),
	importFlows: (flows: FlowExport, onConflict: 'fail' | 'replace' | 'skip' = 'fail') =>
		send<ImportReport>('POST', `/flows/import?on_conflict=${onConflict}`, flows),

	startRun: (flow: string, run: { trigger: string; document?: string; input?: unknown }) =>
		send<RunSummary>('POST', `/flows/${flow}/runs`, run),
	/** Newest first; `before` is the last run of the page before. */
	runs: (
		flow: string,
		page: { status?: RunStatus; before?: string; limit?: number } = {},
		fetch?: Fetch
	) => get<RunSummary[]>(`/flows/${flow}/runs?${query(page)}`, fetch),
	run: (id: string, fetch?: Fetch) => get<Run>(`/runs/${id}`, fetch),
	cancelRun: (id: string) => send<RunSummary>('POST', `/runs/${id}/cancel`),

	/** What we are asked to decide, the most urgent first. */
	tasks: (fetch?: Fetch) => get<Task[]>('/tasks', fetch),
	task: (id: string, fetch?: Fetch) => get<Task>(`/tasks/${id}`, fetch),
	/** 409 if somebody else was first. */
	decide: (id: string, decision: Decision, comment?: string) =>
		send<Task>('POST', `/tasks/${id}/decision`, { decision, comment: comment || undefined })
};

/** Fails if the engine is not there. */
export async function engineVersion(fetch?: Fetch): Promise<string> {
	return (await get<{ version: string }>('/healthz', fetch)).version;
}
