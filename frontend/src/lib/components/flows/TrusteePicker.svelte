<script lang="ts">
	import type { Directory, Trustee } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import type { Somebody } from '#lib/workflow.ts';
	import PeoplePicker from './PeoplePicker.svelte';

	interface Props {
		label: string;
		value: Trustee[];
		directory: Directory;
		nameOf: (user: string) => string;
	}
	let { label, value = $bindable(), directory, nameOf }: Props = $props();

	const everybody = $derived(value.includes('anyone'));
	const people = $derived(value.filter((who): who is Somebody => who !== 'anyone'));
</script>

<div class="flex flex-col gap-1">
	{#if everybody}
		<p class="font-medium">{label}</p>
	{:else}
		<PeoplePicker {label} value={people} {directory} {nameOf} change={(next) => (value = next)} />
	{/if}
	<label class="flex min-h-9 items-center gap-2.5">
		<input
			type="checkbox"
			class="check"
			checked={everybody}
			aria-label="{label} {i18n.t.access.anyone}"
			onchange={(event) => (value = event.currentTarget.checked ? ['anyone', ...people] : people)}
		/>
		{i18n.t.access.anyone}
	</label>
</div>
