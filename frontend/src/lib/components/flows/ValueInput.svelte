<script lang="ts">
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { kindOf } from '#lib/words.ts';
	import type { SettingsProps } from './settings.ts';

	interface Props {
		label: string;
		/** What the value is for: it decides how to enter it. */
		field: string;
		value: string;
		known: SettingsProps<unknown>['known'];
		change: (value: string) => void;
	}
	let { label, field, value, known, change }: Props = $props();
	const t = $derived(i18n.t);

	const definition = $derived(
		known.types.flatMap(({ fields }) => fields).find(({ key }) => `meta.${key}` === field)
	);
	const kind = $derived(kindOf(field, known.types));

	/** By value, the names people know them by. */
	const choices = $derived.by((): [string, string][] | undefined => {
		switch (field) {
			case 'status':
				return Object.entries(t.status);
			case 'doc_type':
				return known.types.map(({ name }) => [name, name]);
			case 'owner':
				return known.directory.users.map(({ name, display_name }) => [name, display_name]);
			case 'folder':
				return known.folders.map(({ path }) => [path, path.slice(1).replaceAll('/', ' / ')]);
		}
		if (kind === 'boolean') return ['true', 'false'].map((value) => [value, t.types.yesNo(value)]);
		if (kind === 'choice') return definition?.options?.map((option) => [option, option]);
	});
	const plain = $derived(!value || !value.includes('{{'));
</script>

<label class="label">
	{label}
	{#if choices && plain}
		<select class="field" {value} onchange={(event) => change(event.currentTarget.value)}>
			<option value="">{t.flows.choose}</option>
			{#each choices as [choice, name] (choice)}<option value={choice}>{name}</option>{/each}
			{#if value && !choices.some(([choice]) => choice === value)}
				<option {value}>{t.flows.gone(value)}</option>
			{/if}
		</select>
	{:else}
		<input
			class="field"
			type={plain && (kind === 'number' || kind === 'date') ? kind : 'text'}
			step="any"
			{value}
			oninput={(event) => change(event.currentTarget.value)}
		/>
	{/if}
</label>
