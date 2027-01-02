<script lang="ts">
	import { resolve } from '$app/paths';
	import FolderDialog from '#lib/components/FolderDialog.svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { GUIDE_STEPS } from '#lib/setup.ts';

	let { data } = $props();
	const t = $derived(i18n.t);
	let creating = $state(false);
</script>

<svelte:head><title>Strata</title></svelte:head>

<div class="flex max-w-prose flex-col items-start gap-4 px-6 py-10 md:px-9">
	<h1>{t.start.title}</h1>
	<p>{data.me.administrator ? t.start.admin : t.start.member}</p>
	{#if data.me.administrator}
		<div class="flex flex-wrap gap-3">
			<button class="btn btn-primary" onclick={() => (creating = true)}>{t.folder.create}</button>
			<a class="btn" href={resolve('/setup/[step]', { step: GUIDE_STEPS[0] })}>{t.start.guide}</a>
		</div>
	{:else}
		<a class="btn" href={resolve('unfiled')}>{t.nav.unfiled}</a>
	{/if}
</div>

{#if creating}
	<FolderDialog folders={data.folders} administrator parent="" onclose={() => (creating = false)} />
{/if}
