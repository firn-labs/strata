<script lang="ts">
	import type { DocumentType } from '#lib/api.ts';
	import { FIELDS } from '#lib/flow.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { fieldName } from '#lib/words.ts';

	interface Props {
		label: string;
		/** `meta.amount`, `title`, `input.rate`, or nothing yet. */
		value: string;
		types: DocumentType[];
		/** Offer only details, not what every document has. */
		detailsOnly?: boolean;
		kept?: string[];
		/** What is used already. */
		taken?: string[];
		change: (field: string) => void;
	}
	let { label, value, types, detailsOnly = false, kept = [], taken = [], change }: Props = $props();
	const t = $derived(i18n.t.flows);

	const OTHER = ' ';
	const known = $derived(types.flatMap(({ fields }) => fields.map(({ key }) => `meta.${key}`)));
	const isListed = (field: string) =>
		known.includes(field) ||
		(!detailsOnly && FIELDS.some((name) => name === field)) ||
		kept.some((name) => `input.${name}` === field);

	/** Details that belong to no type have to be written. */
	let writing = $state(false);
	const other = $derived(writing || (value !== '' && !isListed(value)));
	const free = (field: string) => field === value || !taken.includes(field);

	function choose(chosen: string) {
		writing = chosen === OTHER;
		change(writing ? '' : chosen);
	}
</script>

<label class="label">
	{label}
	<select
		class="field"
		value={other ? OTHER : value}
		onchange={(event) => choose(event.currentTarget.value)}
	>
		<option value="">{t.choose}</option>
		{#if !detailsOnly}
			<optgroup label={t.condition.basics}>
				{#each FIELDS as name (name)}<option value={name}>{t.fields[name]}</option>{/each}
			</optgroup>
		{/if}
		{#each types as { name, fields } (name)}
			{const offered = $derived(fields.filter(({ key }) => free(`meta.${key}`)))}
			{#if offered.length}
				<optgroup label={name}>
					{#each offered as { key, label } (key)}<option value="meta.{key}">{label}</option>{/each}
				</optgroup>
			{/if}
		{/each}
		{#if kept.length}
			<optgroup label={t.condition.kept}>
				{#each kept as name (name)}
					<option value="input.{name}">{fieldName(`input.${name}`, types)}</option>
				{/each}
			</optgroup>
		{/if}
		<option value={OTHER}>{t.details.other}</option>
	</select>
</label>
{#if other}
	<label class="label">
		{t.details.otherName}
		<input
			class="field"
			value={value.replace(/^(meta|input)\./, '')}
			maxlength="100"
			onchange={(event) => {
				const name = event.currentTarget.value.trim();
				const field = value.startsWith('input.') ? `input.${name}` : `meta.${name}`;
				if (name && free(field)) change(field);
				else event.currentTarget.value = value.replace(/^(meta|input)\./, '');
			}}
		/>
	</label>
{/if}
