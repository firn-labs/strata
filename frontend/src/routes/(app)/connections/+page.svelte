<script lang="ts">
	import { invalidate } from '$app/navigation';
	import type { Connection } from '#lib/api.ts';
	import ConnectionDialog from '#lib/components/flows/ConnectionDialog.svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { people } from '#lib/words.ts';

	let { data } = $props();
	const t = $derived(i18n.t.connections);

	let editing = $state<{ connection?: Connection }>();
</script>

<svelte:head><title>{t.title} – Strata</title></svelte:head>

<div class="flex flex-col gap-5 px-4 py-6 md:px-9 md:py-7">
	<header class="flex flex-wrap items-center justify-between gap-4">
		<h1>{t.title}</h1>
		<button class="btn btn-primary" onclick={() => (editing = {})}>{t.create}</button>
	</header>
	<p class="max-w-prose text-muted">{t.intro}</p>
	{#if data.connections.length}
		<table class="table">
			<thead>
				<tr>
					<th scope="col">{t.column.name}</th>
					<th scope="col" class="max-sm:hidden">{t.column.url}</th>
					<th scope="col" class="max-md:hidden">{t.column.access}</th>
					<td></td>
				</tr>
			</thead>
			<tbody>
				{#each data.connections as connection (connection.name)}
					<tr>
						<th scope="row"><span class="font-semibold break-words">{connection.name}</span></th>
						<td class="break-all max-sm:hidden">{connection.url}</td>
						<td class="max-md:hidden">{people(connection.access ?? [], data)}</td>
						<td class="text-right">
							<button
								class="btn"
								aria-label={t.editTitle(connection.name)}
								onclick={() => (editing = { connection })}
							>
								{i18n.t.edit}
							</button>
						</td>
					</tr>
				{/each}
			</tbody>
		</table>
	{:else}
		<p>{t.none}</p>
	{/if}
</div>

{#if editing}
	<ConnectionDialog
		connection={editing.connection}
		taken={data.connections.map(({ name }) => name)}
		directory={data.directory}
		nameOf={data.nameOf}
		onclose={() => (editing = undefined)}
		ondone={() => invalidate('strata:connections')}
	/>
{/if}
