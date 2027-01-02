import type { IconName } from '../Icon.svelte';
import type { FlowNode } from '#lib/workflow.ts';

export function iconOf({ kind, config }: Pick<FlowNode, 'kind' | 'config'>): IconName {
	if ('action' in config) {
		return (
			{
				move: 'folder',
				set_metadata: 'form',
				change_status: 'cycle',
				notify: 'bell',
				call: 'plug'
			} as const
		)[config.action];
	}
	return kind === 'step' ? 'form' : kind === 'trigger' ? 'start' : kind;
}
