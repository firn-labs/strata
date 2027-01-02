<script lang="ts">
	import { goto, invalidate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, contentUrl, type Status } from '#lib/api.ts';
	import Dialog from '#lib/components/Dialog.svelte';
	import DocumentDialog from '#lib/components/DocumentDialog.svelte';
	import StartDialog from '#lib/components/flows/StartDialog.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import Menu from '#lib/components/Menu.svelte';
	import Preview from '#lib/components/Preview.svelte';
	import StatusMark from '#lib/components/StatusMark.svelte';
	import VersionDialog from '#lib/components/VersionDialog.svelte';
	import VersionLayers from '#lib/components/VersionLayers.svelte';
	import { downloadName } from '#lib/files.ts';
	import { startsByHand } from '#lib/flow.ts';
	import { folderName } from '#lib/folders.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { notice } from '#lib/notice.svelte.ts';
	import { missingFields } from '#lib/types.ts';
	import { workflow, type Flow } from '#lib/workflow.ts';

	let { data } = $props();
	const t = $derived(i18n.t.document);
	const doc = $derived(data.document);
	const fields = $derived(data.types.find(({ name }) => name === doc.doc_type)?.fields ?? []);
	const missing = $derived(
		missingFields(
			data.types.find(({ name }) => name === doc.doc_type),
			doc.metadata
		)
	);
	const others = $derived(
		Object.entries(doc.metadata).filter(([name]) => !fields.some(({ key }) => key === name))
	);
	const may = (action: (typeof doc.permitted)[number]) => doc.permitted.includes(action);

	/** An older version being looked at; `null` follows the current one. */
	let older = $state<{ id: string; version: number } | null>(null);

	const shown = $derived(
		(older?.id === doc.id && data.versions.find((v) => v.version === older?.version)) ||
			data.versions.at(-1)
	);
	const outdated = $derived(shown !== undefined && shown.version !== doc.version);

	type Open = 'version' | 'edit' | 'restore' | 'remove' | { to: Status } | { flows: Flow[] };
	let dialog = $state<Open>();
	let comment = $state('');
	const close = () => (dialog = undefined);

	const NEXT: Record<Status, Status[]> = {
		draft: ['in_use'],
		in_use: ['archived'],
		archived: ['in_use', 'deletable'],
		deletable: ['archived']
	};
	const label = (to: Status) =>
		doc.status === 'archived' && to === 'in_use'
			? t.reopen
			: doc.status === 'deletable'
				? t.keep
				: t.to[to];

	const folder = $derived(data.folders.find(({ path }) => path === doc.folder));
	const back = $derived(
		folder ? resolve('/(app)/folders/[id]', { id: folder.id }) : resolve('unfiled')
	);
	const place = $derived(doc.folder ? folderName(doc.folder) : i18n.t.nav.unfiled);

	const refresh = () => invalidate('strata:documents');

	const menu = $derived([
		{ label: t.startFlow, run: chooseFlow },
		...(may('delete') ? [{ label: t.remove, run: () => (dialog = 'remove'), danger: true }] : [])
	]);

	async function chooseFlow() {
		try {
			const flows = await workflow.flows();
			dialog = { flows: flows.filter((flow) => flow.enabled && startsByHand(flow)) };
		} catch (error) {
			notice.show(i18n.error(error), true);
		}
	}

	async function restore() {
		if (shown) await api.restore(doc.id, shown.version);
		older = null;
		await refresh();
	}

	async function changeStatus(to: Status) {
		await api.changeStatus(doc.id, to, comment.trim());
		await refresh();
	}

	async function remove() {
		await api.deleteDocument(doc.id);

		await goto(back);
	}
</script>

<svelte:head><title>{doc.title} – Strata</title></svelte:head>

{#snippet detail(name: string, value: string)}
	<div>
		<dt class="hint">{name}</dt>
		<dd class="break-words">{value}</dd>
	</div>
{/snippet}

<!-- eslint-disable svelte/no-navigation-without-resolve -- resolved above, or the API -->
<header
	class="flex flex-wrap items-center justify-between gap-x-6 gap-y-3 border-b border-line px-4 py-4 md:px-7"
>
	<div class="flex min-w-0 items-center gap-3">
		<a class="btn-icon bg-ice" href={back} aria-label={t.back(place)}>
			<Icon name="back" size={20} />
		</a>
		<div class="min-w-0">
			<p class="text-sm text-muted">{doc.folder?.slice(1).replaceAll('/', ' / ') ?? place}</p>
			<h1 class="text-2xl break-words">{doc.title}</h1>
		</div>
	</div>
	<div class="flex flex-wrap gap-2.5">
		{#if shown}
			<a
				class="btn"
				href={contentUrl(doc.id, shown.version)}
				download={downloadName(doc.title, shown.content_type)}
			>
				{t.download}
			</a>
		{/if}
		{#if may('edit')}
			<button class="btn btn-primary" onclick={() => (dialog = 'version')}>
				<Icon name="upload" />{t.newVersion}
			</button>
		{/if}
		<Menu items={menu} />
	</div>
</header>
<!-- eslint-enable svelte/no-navigation-without-resolve -->

<div
	class="grid flex-1 content-start gap-x-7 gap-y-8 bg-frost px-4 py-6 md:px-7 lg:grid-cols-[16rem_minmax(0,1fr)] lg:grid-rows-[auto_1fr] min-[87.5rem]:grid-cols-[16rem_minmax(0,1fr)_15rem]"
>
	<section
		aria-labelledby="preview"
		class="mx-auto w-full max-w-3xl lg:col-start-2 lg:row-span-2 lg:row-start-1 min-[87.5rem]:row-span-1"
	>
		<h2 id="preview" class="sr-only">{i18n.t.preview.label}</h2>
		{#if outdated && shown}
			<div
				class="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-md bg-amber-pale px-4 py-2.5"
			>
				<span>{t.viewing(shown.version, data.versions.length)}</span>
				<span class="flex flex-wrap gap-2.5">
					{#if may('edit')}
						<button class="btn" onclick={() => (dialog = 'restore')}>{t.restore}</button>
					{/if}
					<button class="btn" onclick={() => (older = null)}>{t.showCurrent}</button>
				</span>
			</div>
		{/if}
		<Preview
			id={doc.id}
			title={doc.title}
			version={shown?.version ?? null}
			contentType={shown?.content_type ?? ''}
			size={shown?.size ?? 0}
		/>
	</section>

	{#if data.versions.length}
		<section aria-labelledby="versions" class="lg:col-start-1 lg:row-start-1">
			<h2 id="versions">{t.versions}</h2>
			<p class="hint mt-1 mb-3.5">{t.thickness}</p>
			<VersionLayers
				versions={data.versions}
				shown={shown?.version ?? null}
				nameOf={data.nameOf}
				onshow={(version) => (older = version === doc.version ? null : { id: doc.id, version })}
			/>
		</section>
	{/if}

	<section
		aria-labelledby="details"
		class="flex flex-col gap-4 lg:col-start-1 min-[87.5rem]:col-start-3 min-[87.5rem]:row-start-1"
	>
		<div class="flex items-center justify-between gap-3">
			<h2 id="details">{t.details}</h2>
			{#if may('edit')}
				<button class="btn" onclick={() => (dialog = 'edit')}>{i18n.t.edit}</button>
			{/if}
		</div>
		<dl class="flex flex-col gap-3">
			<div>
				<dt class="hint">{t.statusField}</dt>
				<dd>
					<StatusMark status={doc.status} />
					{#if may('change_status')}
						<div class="mt-2 flex flex-wrap gap-2">
							{#each NEXT[doc.status] as to (to)}
								<button
									class="btn"
									onclick={() => {
										comment = '';
										dialog = { to };
									}}
								>
									{label(to)}
								</button>
							{/each}
						</div>
					{/if}
				</dd>
			</div>
			{@render detail(t.owner, data.nameOf(doc.owner))}
			{#if doc.doc_type}{@render detail(t.type, doc.doc_type)}{/if}
			{#if doc.keywords.length}{@render detail(t.keywords, doc.keywords.join(', '))}{/if}
			{@render detail(t.classification, i18n.t.classification[doc.classification])}
			{#if doc.retention}
				{@render detail(t.keepUntil, i18n.date(doc.retention.delete_after))}
			{/if}
			{#each fields as { key, label, kind } (key)}
				{#if doc.metadata[key]}
					{@render detail(label, i18n.value(kind, doc.metadata[key]))}
				{:else if missing.some((field) => field.key === key)}
					<div>
						<dt class="hint">{label}</dt>
						<dd class="text-amber">{t.missing}</dd>
					</div>
				{/if}
			{/each}
			{#each others as [name, value] (name)}{@render detail(name, value)}{/each}
			{#if doc.text}{@render detail(t.text, t.textState[doc.text])}{/if}
			<div>
				<dt class="hint">{t.access}</dt>
				<dd>
					{doc.access ? t.accessOwn : doc.folder ? t.accessFolder : t.accessPrivate}
					{#if doc.manageable}
						<a class="link block" href={resolve('/(app)/documents/[id]/access', { id: doc.id })}>
							{i18n.t.edit}
						</a>
					{/if}
				</dd>
			</div>
		</dl>
	</section>
</div>

{#if dialog === 'version'}
	<VersionDialog id={doc.id} onclose={close} ondone={() => ((older = null), refresh())} />
{:else if dialog === 'edit'}
	<DocumentDialog
		document={doc}
		folders={data.folders}
		types={data.types}
		onclose={close}
		ondone={refresh}
	/>
{:else if dialog === 'restore' && shown}
	<Dialog title={t.restore} action={t.restore} submit={restore} onclose={close}>
		<p>{t.restoreText(shown.version)}</p>
	</Dialog>
{:else if dialog === 'remove'}
	<Dialog
		title={t.remove}
		action={t.remove}
		danger
		errors={{ 409: t.blocked }}
		submit={remove}
		onclose={close}
	>
		<p>{t.removeText(doc.title)}</p>
	</Dialog>
{:else if typeof dialog === 'object' && 'flows' in dialog}
	<StartDialog flows={dialog.flows} names={data} document={doc.id} onclose={close} />
{:else if typeof dialog === 'object'}
	{const { to } = $derived(dialog)}
	<Dialog
		title={label(to)}
		action={label(to)}
		errors={missing.length
			? { 422: t.incomplete(missing.map(({ label }) => label).join(', ')) }
			: undefined}
		submit={() => changeStatus(to)}
		onclose={close}
	>
		<p>{t.consequence[to]}</p>
		<label class="label">
			<span>{t.commentField} <span class="hint">({i18n.t.optional})</span></span>
			<input class="field" bind:value={comment} maxlength="500" />
		</label>
	</Dialog>
{/if}
