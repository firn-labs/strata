<script lang="ts">
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { kindOf } from '#lib/words.ts';
	import type { ConditionConfig, Operator } from '#lib/workflow.ts';
	import FieldSelect from './FieldSelect.svelte';
	import type { SettingsProps } from './settings.ts';
	import ValueInput from './ValueInput.svelte';

	let { config, known, kept, change }: SettingsProps<ConditionConfig> = $props();
	const t = $derived(i18n.t.flows.condition);

	const field = $derived(config.field ?? (config.input ? `input.${config.input}` : ''));
	const kind = $derived(kindOf(field, known.types));
	const SAME: Operator[] = ['equals', 'not_equals', 'exists'];
	const ORDERED: Operator[] = [
		'greater_than',
		'at_least',
		'less_than',
		'at_most',
		'equals',
		'not_equals',
		'exists'
	];
	const fits = (kind: ReturnType<typeof kindOf>, field: string) =>
		kind === 'number' || kind === 'date' || (!kind && /^(meta|input)\./.test(field))
			? ORDERED
			: SAME;
	const operators = $derived(
		[...fits(kind, field), config.operator].filter((name, i, all) => all.indexOf(name) === i)
	);

	function look(chosen: string) {
		const operator = fits(kindOf(chosen, known.types), chosen).includes(config.operator)
			? config.operator
			: 'equals';
		const what = chosen.startsWith('input.') ? { input: chosen.slice(6) } : { field: chosen || '' };
		change({ ...what, operator, value: '' });
	}

	/** Numbers are compared by size, so 5 is the same as 5.00. */
	function compare(text: string) {
		const number =
			(kind === 'number' || (!kind && field.startsWith('input.'))) && String(Number(text)) === text;
		change({ ...config, value: number ? Number(text) : text });
	}
</script>

<FieldSelect label={t.field} value={field} types={known.types} {kept} change={look} />
{#if field}
	<label class="label">
		{t.operator}
		<select
			class="field"
			value={config.operator}
			onchange={(event) => change({ ...config, operator: event.currentTarget.value as Operator })}
		>
			{#each operators as name (name)}
				<option value={name}>{(kind === 'date' ? t.dates : t.operators)[name]}</option>
			{/each}
		</select>
	</label>
	{#if config.operator !== 'exists'}
		<ValueInput
			label={t.value}
			{field}
			value={String(config.value ?? '')}
			{known}
			change={compare}
		/>
		{#if field.startsWith('meta.')}<p class="hint">{t.missing}</p>{/if}
	{/if}
{/if}
