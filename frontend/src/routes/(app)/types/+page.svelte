<script lang="ts">
	import { invalidate } from '$app/navigation';
	import type { DocumentType } from '#lib/api.ts';
	import TypeDialog from '#lib/components/TypeDialog.svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';

	let { data } = $props();
	const t = $derived(i18n.t.types);

	let editing = $state<{ type?: DocumentType }>();
</script>

<svelte:head><title>{t.title} – Strata</title></svelte:head>

<div class="flex flex-col gap-5 px-4 py-6 md:px-9 md:py-7">
	<header class="flex flex-wrap items-center justify-between gap-4">
		<h1>{t.title}</h1>
		<button class="btn btn-primary" onclick={() => (editing = {})}>{t.create}</button>
	</header>
	<p class="max-w-prose text-muted">{t.intro}</p>

	{#if data.types.length}
		<table class="table">
			<thead>
				<tr>
					<th scope="col">{t.name}</th>
					<th scope="col">{t.fields}</th>
					<td></td>
				</tr>
			</thead>
			<tbody>
				{#each data.types as type (type.name)}
					<tr>
						<th scope="row"><span class="font-semibold break-words">{type.name}</span></th>
						<td class="break-words">
							{#each type.fields as { key, label, required } (key)}
								<span class="mr-4 inline-block">
									{label}
									{#if required}<span class="text-muted">({t.required})</span>{/if}
								</span>
							{:else}
								<span class="text-muted">{t.noFields}</span>
							{/each}
						</td>
						<td class="text-right">
							<button
								class="btn"
								aria-label={t.editTitle(type.name)}
								onclick={() => (editing = { type })}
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
	<TypeDialog
		type={editing.type}
		onclose={() => (editing = undefined)}
		ondone={() => invalidate('strata:folders')}
	/>
{/if}
