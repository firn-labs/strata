<script lang="ts">
	import { resolve } from '$app/paths';
	import FolderDialog from '#lib/components/FolderDialog.svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';

	let { data } = $props();
	const t = $derived(i18n.t);
	let creating = $state(false);
</script>

<svelte:head><title>Strata</title></svelte:head>

<div class="flex max-w-prose flex-col items-start gap-4 px-6 py-10 md:px-9">
	<h1>{t.start.title}</h1>
	<p>{data.me.administrator ? t.start.admin : t.start.member}</p>
	{#if data.me.administrator}
		<button class="btn btn-primary" onclick={() => (creating = true)}>{t.folder.create}</button>
	{:else}
		<a class="btn" href={resolve('unfiled')}>{t.nav.unfiled}</a>
	{/if}
</div>

{#if creating}
	<FolderDialog folders={data.folders} administrator parent="" onclose={() => (creating = false)} />
{/if}
