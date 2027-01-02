<script lang="ts">
	import type { DocumentType } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import GapMenu from './GapMenu.svelte';

	interface Props {
		label: string;
		hint: string;
		names: string;
		values: string;
		add: string;
		pairs: Record<string, string>;
		/** Offers to insert values from the document. */
		gaps?: { types: DocumentType[]; kept: string[] };
		change: (pairs: Record<string, string>) => void;
	}
	let { label, hint, names, values, add, pairs, gaps, change }: Props = $props();

	// svelte-ignore state_referenced_locally (rows may be incomplete while they are edited)
	let rows = $state(Object.entries(pairs).map(([name, value]) => ({ name, value })));

	/** Half a row counts, so that nobody loses it without noticing. */
	function done() {
		const entered = rows
			.map(({ name, value }) => [name.trim(), value.trim()])
			.filter(([name, value]) => name || value);
		change(Object.fromEntries(entered));
	}
</script>

<fieldset class="flex min-w-0 flex-col gap-3">
	<legend class="mb-1 font-medium">{label}</legend>
	<p class="hint">{hint}</p>
	{#each rows as row, i (row)}
		<div
			role="group"
			aria-label={row.name || names}
			class="flex flex-col gap-2 rounded-md bg-frost p-3"
		>
			<div class="flex gap-2">
				<label class="label min-w-0 flex-1">
					{names}
					<input class="field" bind:value={row.name} maxlength="100" oninput={done} />
				</label>
				<label class="label min-w-0 flex-1">
					{values}
					<input class="field" bind:value={row.value} maxlength="2000" oninput={done} />
				</label>
			</div>
			<div class="flex flex-wrap justify-end gap-2">
				{#if gaps}
					<GapMenu
						{...gaps}
						insert={(gap) => {
							row.value += gap;
							done();
						}}
					/>
				{/if}
				<button
					type="button"
					class="btn"
					aria-label="{i18n.t.remove}: {row.name}"
					onclick={() => {
						rows.splice(i, 1);
						done();
					}}
				>
					{i18n.t.remove}
				</button>
			</div>
		</div>
	{/each}
	<button type="button" class="btn self-start" onclick={() => rows.push({ name: '', value: '' })}>
		{add}
	</button>
</fieldset>
