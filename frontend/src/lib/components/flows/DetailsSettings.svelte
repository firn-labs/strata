<script lang="ts">
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import type { StepConfig } from '#lib/workflow.ts';
	import FieldSelect from './FieldSelect.svelte';
	import GapMenu from './GapMenu.svelte';
	import type { SettingsProps } from './settings.ts';
	import ValueInput from './ValueInput.svelte';

	type Config = Extract<StepConfig, { action: 'set_metadata' }>;
	let { config, known, kept, change }: SettingsProps<Config> = $props();
	const t = $derived(i18n.t.flows.details);

	const rows = $derived(Object.entries(config.values));
	const taken = $derived(rows.map(([key]) => `meta.${key}`));

	function put(i: number, key: string, value: string | null) {
		const values = Object.fromEntries(rows.with(i, [key, value]));
		change({ ...config, values });
	}
</script>

<p class="hint">{t.intro} {t.insertHint}</p>
{#each rows as [key, value], i (i)}
	<div
		role="group"
		aria-label="{t.detail} {i + 1}"
		class="flex flex-col gap-2.5 rounded-md bg-frost p-3"
	>
		<FieldSelect
			label={t.detail}
			value={key && `meta.${key}`}
			types={known.types}
			detailsOnly
			{taken}
			change={(field) => put(i, field.slice(5), value === null ? null : '')}
		/>
		{#if value !== null}
			<ValueInput
				label={t.value}
				field="meta.{key}"
				{value}
				{known}
				change={(value) => put(i, key, value)}
			/>
		{/if}
		<label class="flex min-h-9 items-center gap-2.5">
			<input
				type="checkbox"
				class="check"
				checked={value === null}
				onchange={(event) => put(i, key, event.currentTarget.checked ? null : '')}
			/>
			{t.clear}
		</label>
		<div class="flex flex-wrap justify-end gap-2">
			{#if value !== null}
				<GapMenu types={known.types} {kept} insert={(gap) => put(i, key, value + gap)} />
			{/if}
			{#if rows.length > 1}
				<button
					type="button"
					class="btn"
					onclick={() => change({ ...config, values: Object.fromEntries(rows.toSpliced(i, 1)) })}
				>
					{i18n.t.remove}
				</button>
			{/if}
		</div>
	</div>
{/each}
<button
	type="button"
	class="btn self-start"
	disabled={'' in config.values}
	onclick={() => change({ ...config, values: { ...config.values, '': '' } })}
>
	{t.add}
</button>
