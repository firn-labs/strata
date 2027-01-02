<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import RunMark from '#lib/components/flows/RunMark.svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import type { RunStatus } from '#lib/workflow.ts';

	let { data } = $props();
	const t = $derived(i18n.t.runs);

	const STATUSES: RunStatus[] = ['running', 'waiting', 'completed', 'failed', 'canceled'];

	const address = (query: Record<string, string>) => `?${new URLSearchParams(query)}`;
	const older = $derived(
		address({ ...(data.status && { status: data.status }), before: data.runs.at(-1)?.id ?? '' })
	);
</script>

<svelte:head><title>{t.title(data.flow.name)} – Strata</title></svelte:head>

<div class="flex flex-col gap-5 px-4 py-6 md:px-9 md:py-7">
	<header>
		<a class="link" href={resolve('/(app)/flows/[id]', { id: data.flow.id })}>
			{i18n.t.document.back(data.flow.name)}
		</a>
		<h1 class="mt-1 break-words">{t.title(data.flow.name)}</h1>
	</header>

	<label class="label max-w-64">
		{t.column.state}
		<!-- eslint-disable svelte/no-navigation-without-resolve -- this page with a query -->
		<select
			class="field"
			value={data.status ?? ''}
			onchange={(event) => goto(address({ status: event.currentTarget.value }), { reset: false })}
		>
			<option value="">{t.all}</option>
			{#each STATUSES as status (status)}<option value={status}>{t.status[status]}</option>{/each}
		</select>
	</label>

	{#if data.runs.length}
		<table class="table">
			<thead>
				<tr>
					<th scope="col">{t.column.started}</th>
					<th scope="col">{t.column.state}</th>
					<th scope="col" class="max-sm:hidden">{t.column.by}</th>
					<th scope="col" class="max-sm:hidden">{t.column.steps}</th>
				</tr>
			</thead>
			<tbody>
				{#each data.runs as run (run.id)}
					<tr>
						<th scope="row">
							<a class="link" href={resolve('/(app)/runs/[id]', { id: run.id })}>
								{i18n.moment(run.started_at)}
							</a>
						</th>
						<td><RunMark status={run.status} /></td>
						<td class="text-muted max-sm:hidden">
							{run.triggered_by ? data.nameOf(run.triggered_by) : t.schedule}
						</td>
						<td class="text-muted max-sm:hidden">{run.steps}</td>
					</tr>
				{/each}
			</tbody>
		</table>
		{#if data.more}<a class="btn self-start" href={older}>{t.older}</a>{/if}
		<!-- eslint-enable svelte/no-navigation-without-resolve -->
	{:else}
		<p>{page.url.search ? t.noneLike : t.none}</p>
	{/if}
</div>
