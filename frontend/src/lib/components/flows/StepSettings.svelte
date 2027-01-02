<script lang="ts">
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import type { StepConfig } from '#lib/workflow.ts';
	import CallSettings from './CallSettings.svelte';
	import DetailsSettings from './DetailsSettings.svelte';
	import FolderSelect from './FolderSelect.svelte';
	import PeoplePicker from './PeoplePicker.svelte';
	import type { SettingsProps } from './settings.ts';

	let { config, known, kept, change }: SettingsProps<StepConfig> = $props();
	const t = $derived(i18n.t.flows);

	const STATUSES = ['in_use', 'archived', 'deletable'] as const;
</script>

{#if config.action === 'move'}
	<FolderSelect
		label={t.folder}
		value={config.folder}
		folders={known.folders}
		change={(folder) => change({ ...config, folder })}
	/>
{:else if config.action === 'set_metadata'}
	<DetailsSettings {config} {known} {kept} {change} />
{:else if config.action === 'change_status'}
	<label class="label">
		{t.status.to}
		<select
			class="field"
			value={config.to}
			onchange={(event) =>
				change({ ...config, to: event.currentTarget.value as (typeof STATUSES)[number] })}
		>
			{#each STATUSES as status (status)}
				<option value={status}>{i18n.t.status[status]}</option>
			{/each}
		</select>
	</label>
	<label class="label">
		<span>{t.status.comment} <span class="hint">({i18n.t.optional})</span></span>
		<input
			class="field"
			maxlength="500"
			value={config.comment ?? ''}
			oninput={(event) => change({ ...config, comment: event.currentTarget.value })}
		/>
	</label>
{:else if config.action === 'notify'}
	<PeoplePicker
		label={t.people.who}
		value={config.to}
		directory={known.directory}
		nameOf={known.nameOf}
		change={(to) => change({ ...config, to })}
	/>
	<label class="label">
		{t.notify.text}
		<textarea
			class="field py-2"
			rows="4"
			maxlength="4000"
			value={config.text}
			oninput={(event) => change({ ...config, text: event.currentTarget.value })}></textarea>
		<span class="hint">{t.notify.hint}</span>
	</label>
{:else}
	<CallSettings {config} {known} {kept} {change} />
{/if}
