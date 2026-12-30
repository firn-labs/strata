<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { i18n } from '#lib/i18n/index.svelte.ts';

	const t = $derived(i18n.t);
	const text = $derived(
		page.status === 404
			? t.errors.notFound
			: page.status === 403
				? t.errors.forbidden
				: page.status === 503
					? t.errors.offline
					: t.errors.server
	);
</script>

<svelte:head><title>Strata</title></svelte:head>

<div class="flex max-w-prose flex-col items-start gap-4 px-6 py-10 md:px-9">
	<h1>{page.status === 404 ? t.errors.pageNotFound : text}</h1>
	{#if page.status === 404}<p>{text}</p>{/if}
	<a class="btn" href={resolve('/(app)')}>{t.errors.toStart}</a>
</div>
