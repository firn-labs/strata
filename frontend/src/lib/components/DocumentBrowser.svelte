<script lang="ts">
	import type { Snippet } from 'svelte';
	import { MediaQuery } from 'svelte/reactivity';
	import { resolve } from '$app/paths';
	import type { Document, Status } from '#lib/api.ts';
	import {
		carriesDocument,
		carriesFiles,
		dragDocument,
		droppedFiles,
		filing
	} from '#lib/filing.svelte.ts';
	import { extensionOf, formatSize } from '#lib/files.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import FilingPanel from './FilingPanel.svelte';
	import Icon from './Icon.svelte';
	import Preview from './Preview.svelte';
	import StatusMark from './StatusMark.svelte';
	import VersionGlyph from './VersionGlyph.svelte';

	interface Props {
		title: string;
		/** The folders above. */
		subtitle?: string;
		/** `null` for documents outside any folder. */
		folder: string | null;
		mayFile: boolean;
		documents: Document[];
		nameOf: (user: string) => string;
		actions?: Snippet;
		intro?: Snippet;
	}
	let { title, subtitle, folder, mayFile, documents, nameOf, actions, intro }: Props = $props();
	const t = $derived(i18n.t);

	const STATUSES: Status[] = ['draft', 'in_use', 'archived', 'deletable'];
	let text = $state('');
	let status = $state<Status | ''>('');

	type Column = 'title' | 'status' | 'owner' | 'updated';
	const COLUMNS: { column: Column; style: string }[] = [
		{ column: 'title', style: '' },
		{ column: 'status', style: 'w-36' },
		{ column: 'owner', style: 'hidden w-36 lg:table-cell' },
		{ column: 'updated', style: 'hidden w-32 sm:table-cell' }
	];
	const columns = $derived(COLUMNS.filter(({ column }) => !(previewing && column === 'owner')));
	let sorting = $state<{ column: Column; descending: boolean }>({
		column: 'title',
		descending: false
	});

	const shown = $derived.by(() => {
		const { compare } = new Intl.Collator(i18n.locale, { numeric: true, sensitivity: 'base' });
		const by: Record<Column, (a: Document, b: Document) => number> = {
			title: (a, b) => compare(a.title, b.title),
			status: (a, b) => STATUSES.indexOf(a.status) - STATUSES.indexOf(b.status),
			owner: (a, b) => compare(nameOf(a.owner), nameOf(b.owner)),
			updated: (a, b) => Date.parse(a.updated_at) - Date.parse(b.updated_at)
		};
		const wanted = text.trim().toLocaleLowerCase(i18n.locale);
		const direction = sorting.descending ? -1 : 1;
		return documents
			.filter((d) => d.title.toLocaleLowerCase(i18n.locale).includes(wanted))
			.filter((d) => !status || d.status === status)
			.sort((a, b) => direction * by[sorting.column](a, b) || compare(a.title, b.title));
	});

	function sortBy(column: Column) {
		sorting = { column, descending: sorting.column === column && !sorting.descending };
	}

	// Beside the list there is only room for a preview on wide screens.
	const STORED = 'strata.preview';
	const wide = new MediaQuery('min-width: 1180px');
	let wanted = $state(localStorage.getItem(STORED) !== 'off');
	const previewing = $derived(wide.current && wanted);
	let selectedId = $state<string>();
	const selected = $derived(shown.find(({ id }) => id === selectedId));

	function togglePreview() {
		wanted = !wanted;
		localStorage.setItem(STORED, wanted ? 'on' : 'off');
	}

	function onpick(event: MouseEvent, id: string) {
		const elsewhere = event.ctrlKey || event.metaKey || event.shiftKey || event.altKey;
		// A second click opens the document, as the link says.
		if (!previewing || elsewhere || selectedId === id) return;
		event.preventDefault();
		selectedId = id;
	}

	let rows = $state<HTMLElement>();
	function onkeydown(event: KeyboardEvent) {
		const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
		const links = [...(rows?.querySelectorAll<HTMLElement>('[data-document]') ?? [])];
		const at = links.indexOf(event.target as HTMLElement);
		if (!step || at < 0) return;
		event.preventDefault();
		const next = links[at + step];
		next?.focus();
		if (next && previewing) selectedId = next.dataset.document;
	}

	/** Entering a child fires before leaving its parent, so this counts. */
	let over = $state(0);
	const accepts = (event: DragEvent) =>
		mayFile && !filing.sending && carriesFiles(event) && !carriesDocument(event);

	function ondrop(event: DragEvent) {
		over = 0;
		if (!accepts(event)) return;
		event.preventDefault();
		const { files, folders } = droppedFiles(event);
		filing.start(folder, files, folders);
	}

	const filingHere = $derived(filing.open && filing.folder === folder && mayFile);

	function facts(document: Document): string {
		if (!document.content || !document.version) return t.documents.noContent;
		const { content_type, size } = document.content;
		return [
			extensionOf(content_type).toUpperCase(),
			formatSize(size, i18n.locale),
			t.documents.versions(document.version)
		]
			.filter(Boolean)
			.join(', ');
	}
</script>

<div
	role="group"
	class="relative flex flex-1"
	ondragenter={(event) => accepts(event) && over++}
	ondragleave={() => over > 0 && over--}
	ondragover={(event) => accepts(event) && event.preventDefault()}
	{ondrop}
>
	{#if over}
		<div
			class="pointer-events-none absolute inset-3 z-20 flex items-center justify-center rounded-lg border-2 border-dashed border-glacier bg-white/90 text-xl font-semibold text-glacier"
		>
			{t.filing.drop(title)}
		</div>
	{/if}

	<div class="flex min-w-0 flex-1 flex-col gap-5 px-4 py-6 md:px-9 md:py-7">
		<header class="flex flex-wrap items-end justify-between gap-4">
			<div>
				{#if subtitle}<p class="text-sm text-muted">{subtitle}</p>{/if}
				<h1 class="break-words">{title}</h1>
			</div>
			<div class="flex flex-wrap gap-2.5">
				{@render actions?.()}
				{#if mayFile && !filingHere}
					<button
						class="btn btn-primary"
						disabled={filing.sending}
						onclick={() => filing.start(folder)}
					>
						<Icon name="upload" />{t.filing.action}
					</button>
				{/if}
			</div>
		</header>

		{@render intro?.()}

		{#if filingHere}<FilingPanel {title} {documents} />{/if}

		{#if documents.length}
			<div class="flex flex-wrap items-center gap-x-5 gap-y-2.5">
				<label class="flex items-center gap-2.5 whitespace-nowrap text-muted">
					{t.documents.title}
					<input type="search" class="field max-w-52 min-w-0" bind:value={text} />
				</label>
				<label class="flex items-center gap-2.5 whitespace-nowrap text-muted">
					{t.documents.status}
					<select class="field max-w-40" bind:value={status}>
						<option value="">{t.documents.allStatuses}</option>
						{#each STATUSES as s (s)}<option value={s}>{t.status[s]}</option>{/each}
					</select>
				</label>
				{#if wide.current}
					<button class="btn ml-auto" aria-pressed={wanted} onclick={togglePreview}>
						<span
							class="check flex items-center justify-center rounded border border-edge {wanted
								? 'border-glacier bg-glacier text-white'
								: ''}"
						>
							{#if wanted}<svg
									aria-hidden="true"
									width="12"
									height="12"
									viewBox="0 0 12 12"
									fill="none"
									stroke="currentColor"
									stroke-width="2"
								>
									<path d="m2 6 3 3 5-6" />
								</svg>{/if}
						</span>
						{t.documents.preview}
					</button>
				{/if}
			</div>

			{#if shown.length}
				<!-- svelte-ignore a11y_no_noninteractive_element_interactions (moves between the links) -->
				<table class="table table-fixed" bind:this={rows} {onkeydown}>
					<thead>
						<tr>
							{#each columns as { column, style } (column)}
								<th
									scope="col"
									class={style}
									aria-sort={sorting.column !== column
										? 'none'
										: sorting.descending
											? 'descending'
											: 'ascending'}
								>
									<button class="min-h-8 font-medium" onclick={() => sortBy(column)}>
										{t.documents.column[column]}
										{#if sorting.column === column}<span aria-hidden="true">
												{sorting.descending ? '↓' : '↑'}
											</span>{/if}
									</button>
								</th>
							{/each}
						</tr>
					</thead>
					<tbody>
						{#each shown as document (document.id)}
							{const active = $derived(previewing && document.id === selectedId)}
							<tr
								draggable="true"
								ondragstart={(event) => dragDocument(event, document)}
								class={active ? 'bg-ice' : 'hover:bg-frost'}
							>
								<th scope="row" class="!p-0">
									<a
										href={resolve('/(app)/documents/[id]', { id: document.id })}
										data-document={document.id}
										aria-current={active ? 'true' : undefined}
										draggable="false"
										class="flex items-center gap-3.5 px-3 py-2.5 outline-offset-[-3px]"
										onclick={(event) => onpick(event, document.id)}
									>
										<VersionGlyph versions={document.version ?? 0} />
										<span class="min-w-0">
											<span class="block font-semibold break-words">{document.title}</span>
											<span class="hint">{facts(document)}</span>
										</span>
									</a>
								</th>
								<td><StatusMark status={document.status} /></td>
								{#if !previewing}
									<td class="hidden break-words lg:table-cell">{nameOf(document.owner)}</td>
								{/if}
								<td class="hidden sm:table-cell">{i18n.date(document.updated_at)}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			{:else}
				<p class="flex flex-wrap items-center gap-3">
					{t.documents.noMatch}
					<button
						class="btn"
						onclick={() => {
							text = '';
							status = '';
						}}
					>
						{t.documents.clearFilter}
					</button>
				</p>
			{/if}
		{:else if !filingHere && (mayFile || !intro)}
			<div class="rounded-lg bg-frost px-6 py-10 text-center">
				<p class="text-lg font-semibold">{t.documents.empty}</p>
				<p class="mt-1 text-muted">
					{mayFile ? t.documents.emptyFiling : t.documents.emptyReading}
				</p>
			</div>
		{/if}
	</div>

	{#if previewing && documents.length}
		<aside
			aria-label={t.preview.label}
			class="sticky top-0 flex h-screen w-2/5 max-w-2xl shrink-0 flex-col gap-4 border-l border-line bg-frost p-5"
		>
			{#if selected}
				<header class="flex items-start justify-between gap-3">
					<h2 class="min-w-0 text-xl break-words">{selected.title}</h2>
					<a class="btn shrink-0" href={resolve('/(app)/documents/[id]', { id: selected.id })}>
						{t.documents.open}
					</a>
				</header>
				<div class="min-h-0 flex-1 overflow-auto">
					<Preview
						id={selected.id}
						title={selected.title}
						version={selected.version}
						contentType={selected.content?.content_type ?? ''}
						size={selected.content?.size ?? 0}
					/>
				</div>
			{:else}
				<p class="m-auto text-muted">{t.documents.selectHint}</p>
			{/if}
		</aside>
	{/if}
</div>
