<script lang="ts">
	import DocumentBrowser from '#lib/components/DocumentBrowser.svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';

	let { data } = $props();
</script>

<svelte:head><title>{i18n.t.nav.unfiled} – Strata</title></svelte:head>

<DocumentBrowser
	title={i18n.t.nav.unfiled}
	folder={null}
	mayFile
	documents={data.documents}
	nameOf={data.nameOf}
>
	{#snippet intro()}<p class="text-muted">{i18n.t.documents.unfiledIntro}</p>{/snippet}
</DocumentBrowser>
