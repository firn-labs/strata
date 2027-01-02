<script lang="ts">
	import type { Folder } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';

	interface Props {
		label: string;
		value: string | undefined;
		folders: Folder[];
		/** What no folder means, where it means something. */
		any?: string;
		change: (path: string) => void;
	}
	let { label, value = '', folders, any, change }: Props = $props();
	const t = $derived(i18n.t.flows);
</script>

<label class="label">
	{label}
	<select class="field" {value} onchange={(event) => change(event.currentTarget.value)}>
		<option value="">{any ?? t.choose}</option>
		{#if value && !folders.some(({ path }) => path === value)}
			<option {value}>{t.gone(value)}</option>
		{/if}
		{#each folders as { id, path } (id)}
			<option value={path}>{path.slice(1).replaceAll('/', ' / ')}</option>
		{/each}
	</select>
</label>
