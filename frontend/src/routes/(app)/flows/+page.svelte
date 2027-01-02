<script lang="ts">
	import { goto, invalidate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import Dialog from '#lib/components/Dialog.svelte';
	import ImportDialog from '#lib/components/flows/ImportDialog.svelte';
	import Menu from '#lib/components/Menu.svelte';
	import { downloadJson } from '#lib/download.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { notice } from '#lib/notice.svelte.ts';
	import { TEMPLATES, type Template } from '#lib/templates.ts';
	import { workflow, type Flow } from '#lib/workflow.ts';

	let { data } = $props();
	const t = $derived(i18n.t.flows);

	let dialog = $state<'create' | 'import'>();
	let template = $state<Template>(TEMPLATES[0]);

	const menu = $derived([
		...(data.flows.length
			? [
					{
						label: t.exportAll,
						run: async () => {
							try {
								downloadJson('strata-flows', await workflow.exportFlows());
							} catch (error) {
								notice.show(i18n.error(error), true);
							}
						}
					}
				]
			: []),
		...(data.me.administrator ? [{ label: t.import, run: () => (dialog = 'import') }] : [])
	]);

	async function begin() {
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- with a query
		await goto(`${resolve('flows/new')}?template=${template}`);
	}
</script>

<svelte:head><title>{t.title} – Strata</title></svelte:head>

{#snippet state(flow: Flow)}
	<span class="font-semibold {flow.enabled ? 'text-glacier' : 'text-muted'}">
		{flow.enabled ? t.on : t.off}
	</span>
	{#if flow.problems?.length}
		<span class="block text-sm text-amber">{t.needsWork}</span>
	{:else if flow.trigger_problem}
		<span class="block text-sm text-amber">{t.didNotStart}</span>
	{/if}
{/snippet}

<div class="flex flex-col gap-5 px-4 py-6 md:px-9 md:py-7">
	<header class="flex flex-wrap items-center justify-between gap-4">
		<h1>{t.title}</h1>
		<div class="flex flex-wrap gap-2.5">
			<button class="btn btn-primary" onclick={() => (dialog = 'create')}>{t.create}</button>
			{#if menu.length}<Menu items={menu} />{/if}
		</div>
	</header>
	<p class="max-w-prose text-muted">{t.intro}</p>

	{#if data.flows.length}
		<table class="table">
			<thead>
				<tr>
					<th scope="col">{t.column.name}</th>
					<th scope="col">{t.column.state}</th>
					<th scope="col" class="max-md:hidden">{t.column.rights}</th>
					<td></td>
				</tr>
			</thead>
			<tbody>
				{#each data.flows as flow (flow.id)}
					<tr>
						<th scope="row">
							<a
								class="link font-semibold break-words"
								href={resolve('/(app)/flows/[id]', { id: flow.id })}
							>
								{flow.name}
							</a>
						</th>
						<td>{@render state(flow)}</td>
						<td class="text-muted max-md:hidden">
							{flow.responsible ? data.nameOf(flow.responsible) : t.nobody}
						</td>
						<td class="text-right">
							<a
								class="btn"
								href={resolve('/(app)/flows/[id]/runs', { id: flow.id })}
								aria-label={i18n.t.runs.title(flow.name)}
							>
								{t.editor.runs}
							</a>
						</td>
					</tr>
				{/each}
			</tbody>
		</table>
	{:else}
		<p>{t.none}</p>
	{/if}
</div>

{#if dialog === 'create'}
	<Dialog
		title={t.templates.title}
		action={t.create}
		submit={begin}
		onclose={() => (dialog = undefined)}
	>
		<fieldset class="flex flex-col gap-1">
			<legend class="sr-only">{t.templates.title}</legend>
			{#each TEMPLATES as name (name)}
				<label
					class="flex items-start gap-3 rounded-md px-2.5 py-2.5 hover:bg-frost has-checked:bg-ice"
				>
					<input type="radio" class="check mt-0.5" value={name} bind:group={template} />
					<span class="leading-snug">
						<span class="block font-semibold">{t.templates[name].name}</span>
						<span class="text-sm text-muted">{t.templates[name].text}</span>
					</span>
				</label>
			{/each}
		</fieldset>
	</Dialog>
{:else if dialog === 'import'}
	<ImportDialog onclose={() => (dialog = undefined)} ondone={() => invalidate('strata:flows')} />
{/if}
