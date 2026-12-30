<script lang="ts">
	import type { Field } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';

	interface Props {
		fields: Field[];
		/** By key, in the form the server stores. */
		values: Record<string, string>;
		/** Whether what is mandatory has to be there now. */
		complete: boolean;
		disabled?: boolean;
	}
	let { fields, values = $bindable(), complete, disabled = false }: Props = $props();
	const t = $derived(i18n.t);

	const INPUTS = { text: 'text', number: 'number', date: 'date' } as const;
</script>

{#each fields as { key, label, kind, required, options = [] } (key)}
	<label class="label">
		<span>
			{label}
			{#if !required}<span class="hint">({t.optional})</span>{/if}
		</span>
		{#if kind === 'boolean' || kind === 'choice'}
			{const value = $derived(values[key] ?? '')}
			{const choices = $derived(kind === 'boolean' ? ['true', 'false'] : options)}
			<select
				class="field"
				bind:value={() => value, (chosen) => (values[key] = chosen)}
				required={required && complete}
				{disabled}
			>
				<option value=""></option>
				{#each choices as choice (choice)}
					<option value={choice}>{kind === 'boolean' ? t.types.yesNo(choice) : choice}</option>
				{/each}
				<!-- What is stored but no longer offered must not vanish unnoticed. -->
				{#if value && !choices.includes(value)}<option {value}>{value}</option>{/if}
			</select>
		{:else}
			<!-- The browser accepts numbers and dates as people here write them. -->
			<input
				class="field"
				type={INPUTS[kind]}
				step={kind === 'number' ? 'any' : undefined}
				value={values[key] ?? ''}
				oninput={(event) => (values[key] = event.currentTarget.value)}
				required={required && complete}
				{disabled}
			/>
		{/if}
	</label>
{/each}
