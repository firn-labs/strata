import type { FlowDraft, Known } from './flow';
import { i18n } from './i18n/index.svelte';

export const TEMPLATES = ['approval', 'review', 'inbox', 'reminder', 'empty'] as const;
export type Template = (typeof TEMPLATES)[number];

export const isTemplate = (name: string | null): name is Template =>
	TEMPLATES.some((template) => template === name);

export const timeZone = () => Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';

/** A flow to start from. What only its author can know is left open. */
export function fromTemplate(template: Template, me: string, types: Known['types']): FlowDraft {
	const t = i18n.t.flows.templates;
	const myself = [{ user: me }];
	const name = template === 'empty' ? '' : t[template].name;
	switch (template) {
		case 'approval': {
			// Most likely invoices: the first type that has an amount.
			const type = types.find(({ fields }) => fields.some(({ kind }) => kind === 'number'));
			const amount = type?.fields.find(({ kind }) => kind === 'number');
			return {
				name,
				nodes: [
					{
						id: 'start',
						kind: 'trigger',
						config: { source: 'status_changed', to: 'in_use', doc_type: type?.name ?? '' }
					},
					{
						id: 'large',
						kind: 'condition',
						config: {
							field: amount ? `meta.${amount.key}` : '',
							operator: 'greater_than',
							value: 1000
						}
					},
					{
						id: 'approval',
						kind: 'approval',
						config: { assignees: [], instructions: t.approval.instructions, due_days: 3 }
					},
					{ id: 'move', kind: 'step', config: { action: 'move', folder: '' } },
					{
						id: 'notify',
						kind: 'step',
						config: { action: 'notify', to: myself, text: t.approval.rejected }
					}
				],
				edges: [
					{ from: 'start', to: 'large' },
					{ from: 'large', to: 'approval', branch: 'true' },
					{ from: 'large', to: 'move', branch: 'false' },
					{ from: 'approval', to: 'move', branch: 'approved' },
					{ from: 'approval', to: 'notify', branch: 'rejected' }
				]
			};
		}
		case 'review':
			return {
				name,
				nodes: [
					{ id: 'start', kind: 'trigger', config: { source: 'manual' } },
					{
						id: 'approval',
						kind: 'approval',
						config: { assignees: [], instructions: t.review.instructions }
					},
					{ id: 'archive', kind: 'step', config: { action: 'change_status', to: 'archived' } },
					{
						id: 'notify',
						kind: 'step',
						config: { action: 'notify', to: myself, text: t.review.rejected }
					}
				],
				edges: [
					{ from: 'start', to: 'approval' },
					{ from: 'approval', to: 'archive', branch: 'approved' },
					{ from: 'approval', to: 'notify', branch: 'rejected' }
				]
			};
		case 'inbox':
			return {
				name,
				nodes: [
					{ id: 'start', kind: 'trigger', config: { source: 'status_changed', to: 'in_use' } },
					{
						id: 'notify',
						kind: 'step',
						config: { action: 'notify', to: [], text: t.inbox.message }
					}
				],
				edges: [{ from: 'start', to: 'notify' }]
			};
		case 'reminder':
			return {
				name,
				nodes: [
					{
						id: 'start',
						kind: 'trigger',
						config: {
							source: 'schedule',
							at: '08:00',
							time_zone: timeZone(),
							weekdays: ['monday']
						}
					},
					{
						id: 'notify',
						kind: 'step',
						config: { action: 'notify', to: [], text: t.reminder.message }
					}
				],
				edges: [{ from: 'start', to: 'notify' }]
			};
		case 'empty':
			return {
				name,
				nodes: [{ id: 'start', kind: 'trigger', config: { source: 'manual' } }],
				edges: []
			};
	}
}
