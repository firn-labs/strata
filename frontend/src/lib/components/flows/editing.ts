import type { Exit } from '#lib/flow.ts';
import type { FlowNode } from '#lib/workflow.ts';

/** One step as the diagram and the list show it. */
export interface Shown {
	node: FlowNode;
	title: string;
	text: string;
	/** `problem` keeps the flow from being saved. */
	state: 'fine' | 'problem' | 'warning';
	exits: { exit: Exit; label: string; next: string[] }[];
}

/** What both of them can do. */
export interface Actions {
	select: (id: string) => void;
	/** Ask what comes next. Missing if the flow cannot be changed. */
	add?: (from: string, exit: Exit) => void;
	connect?: (from: string, to: string, exit: Exit) => void;
	mayConnect: (from: string, to: string, exit: Exit) => boolean;
}
