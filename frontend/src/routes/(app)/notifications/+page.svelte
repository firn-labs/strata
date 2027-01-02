<script lang="ts">
	import { invalidate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { inbox } from '#lib/inbox.svelte.ts';
	import { notice } from '#lib/notice.svelte.ts';

	let { data } = $props();
	const t = $derived(i18n.t.notifications);

	async function read(which: Parameters<typeof api.markRead>[0]) {
		try {
			await api.markRead(which);
			await Promise.all([invalidate('strata:notifications'), inbox.refresh()]);
		} catch (error) {
			notice.show(i18n.error(error), true);
		}
	}
</script>

<svelte:head><title>{t.title} – Strata</title></svelte:head>

<div class="flex max-w-4xl flex-col gap-5 px-4 py-6 md:px-9 md:py-7">
	<header class="flex flex-wrap items-center justify-between gap-4">
		<h1>{t.title}</h1>
		{#if data.notifications.some(({ read }) => !read)}
			<button class="btn" onclick={() => read({ up_to: data.notifications[0].id })}>
				{t.readAll}
			</button>
		{/if}
	</header>
	{#if data.notifications.length}
		<ul class="flex flex-col">
			{#each data.notifications as news (news.id)}
				{const done = $derived(() => !news.read && read({ id: news.id }))}
				<li class="flex flex-col gap-1 border-b border-line py-3.5">
					<div class="flex flex-wrap items-baseline justify-between gap-x-4">
						<h2 class="text-base break-words {news.read ? 'font-medium' : ''}">
							{#if !news.read}
								<span class="mr-1 rounded bg-glacier px-1.5 py-0.5 text-sm text-white">
									{t.unread}
								</span>
							{/if}
							{t.kind[news.kind](news.subject)}
						</h2>
						<time class="text-sm text-muted" datetime={news.created_at}>
							{i18n.moment(news.created_at)}
						</time>
					</div>
					{#if news.text}<p class="break-words whitespace-pre-line">{news.text}</p>{/if}
					<p class="flex flex-wrap gap-x-5">
						{#if news.document}
							<a
								class="link"
								href={resolve('/(app)/documents/[id]', { id: news.document.id })}
								onclick={done}
							>
								{news.document.title}
							</a>
						{/if}
						{#if news.task}
							<a class="link" href={resolve('/(app)/tasks/[id]', { id: news.task })} onclick={done}>
								{t.toTask}
							</a>
						{/if}
					</p>
				</li>
			{/each}
		</ul>
		{#if data.more}
			<!-- eslint-disable svelte/no-navigation-without-resolve -- this page with a query -->
			<a class="btn self-start" href="?before={data.notifications.at(-1)?.id}">{t.older}</a>
			<!-- eslint-enable svelte/no-navigation-without-resolve -->
		{/if}
	{:else}
		<p>{t.none}</p>
	{/if}
</div>
