<script lang="ts">
	import { resolve } from '$app/paths';
	import Icon from '#lib/components/Icon.svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';

	let { data } = $props();
	const t = $derived(i18n.t.tasks);
</script>

<svelte:head><title>{t.title} – Strata</title></svelte:head>

<div class="flex max-w-4xl flex-col gap-5 px-4 py-6 md:px-9 md:py-7">
	<h1>{t.title}</h1>
	{#if data.tasks.length}
		<ul class="flex flex-col gap-3">
			{#each data.tasks as task (task.id)}
				{const title = $derived(task.document && data.titles.get(task.document))}
				<li class="relative rounded-md bg-frost px-4 py-3.5 hover:bg-ice">
					<div class="flex flex-wrap items-baseline justify-between gap-x-4">
						<a
							class="link font-semibold break-words after:absolute after:inset-0"
							href={resolve('/(app)/tasks/[id]', { id: task.id })}
						>
							{title ?? task.flow_name}
						</a>
						<span
							class="inline-flex items-center gap-1.5 {task.overdue
								? 'font-semibold text-alarm'
								: 'text-muted'}"
						>
							{#if task.due_at && task.overdue}
								<Icon name="warning" size={16} />{t.overdue(i18n.date(task.due_at))}
							{:else}
								{task.due_at ? t.due(i18n.date(task.due_at)) : t.since(i18n.date(task.created_at))}
							{/if}
						</span>
					</div>
					{#if task.instructions}<p class="mt-0.5 line-clamp-2">{task.instructions}</p>{/if}
					<p class="mt-0.5 text-sm text-muted">{t.from(task.flow_name)}</p>
				</li>
			{/each}
		</ul>
	{:else}
		<p class="text-lg">{t.none}</p>
		<p class="text-muted">{t.noneHint}</p>
	{/if}
</div>
