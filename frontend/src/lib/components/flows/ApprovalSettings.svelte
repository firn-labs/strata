<script lang="ts">
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import type { ApprovalConfig } from '#lib/workflow.ts';
	import PeoplePicker from './PeoplePicker.svelte';
	import type { SettingsProps } from './settings.ts';

	let { config, known, change }: SettingsProps<ApprovalConfig> = $props();
	const t = $derived(i18n.t.flows);
</script>

<PeoplePicker
	label={t.people.assignees}
	hint={t.people.assigneesHint}
	value={config.assignees}
	directory={known.directory}
	nameOf={known.nameOf}
	change={(assignees) => change({ ...config, assignees })}
/>
<label class="label">
	<span>{t.approval.instructions} <span class="hint">({i18n.t.optional})</span></span>
	<textarea
		class="field py-2"
		rows="3"
		maxlength="4000"
		value={config.instructions ?? ''}
		oninput={(event) => change({ ...config, instructions: event.currentTarget.value })}></textarea>
</label>
<label class="label">
	<span>{t.approval.due} <span class="hint">({i18n.t.optional})</span></span>
	<input
		class="field max-w-32"
		type="number"
		min="1"
		max="365"
		value={config.due_days ?? ''}
		oninput={(event) => {
			const days = Math.trunc(event.currentTarget.valueAsNumber);
			change({ ...config, due_days: days >= 1 ? Math.min(days, 365) : undefined });
		}}
	/>
	<span class="hint">{t.approval.dueHint}</span>
</label>
{#if config.due_days}
	<PeoplePicker
		label={t.approval.escalate}
		value={config.escalate_to ?? []}
		directory={known.directory}
		nameOf={known.nameOf}
		change={(escalate_to) => change({ ...config, escalate_to })}
	/>
{/if}
