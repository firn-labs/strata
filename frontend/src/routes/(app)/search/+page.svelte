<script lang="ts">
	import { MediaQuery, SvelteURLSearchParams } from 'svelte/reactivity';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import type { Status } from '#lib/api.ts';
	import StatusMark from '#lib/components/StatusMark.svelte';
	import { extensionOf } from '#lib/files.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { highlight } from '#lib/search.ts';

	let { data } = $props();
	const t = $derived(i18n.t.search);

	const STATUSES: Status[] = ['draft', 'in_use', 'archived', 'deletable'];
	const given = $derived(page.url.searchParams);
	const text = $derived(given.get('text') ?? '');

	// Text fields need no filter of their own: words find them.
	const fields = $derived(
		(data.types.find(({ name }) => name === given.get('type'))?.fields ?? []).filter(
			({ kind }) => kind !== 'text'
		)
	);

	function address(changes: Record<string, string>): string {
		const params = new SvelteURLSearchParams([...given]);
		if (!('page' in changes)) params.delete('page');
		for (const [name, value] of Object.entries(changes)) params.set(name, value);
		return `${resolve('search')}?${params}`;
	}

	/** On small screens the filters would push the results out of sight. */
	const wide = new MediaQuery('min-width: 768px');

	let form: HTMLFormElement;
	async function submit(event: SubmitEvent) {
		event.preventDefault();
		const entered = [...new FormData(form)]
			.map(([name, value]) => [name, String(value).trim()])
			.filter(([, value]) => value);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- with a query
		await goto(`${resolve('search')}?${new URLSearchParams(entered)}`, { reset: false });
	}
	const apply = () => form.requestSubmit();
</script>

<svelte:head><title>{text ? `${text} – ` : ''}{t.title} – Strata</title></svelte:head>

{#snippet range(name: string, label: string, type: 'date' | 'number', from: string, to: string)}
	<fieldset class="flex flex-col gap-1">
		<legend class="mb-1 font-medium">{label}</legend>
		<span class="flex flex-wrap gap-2">
			{#each [[from, t.range.from], [to, t.range.to]] as [end, word] (end)}
				<label class="flex items-center gap-2 text-muted">
					{word}
					<input
						class="field {type === 'date' ? 'w-40' : 'w-28'}"
						aria-label="{label} {word}"
						{type}
						step={type === 'number' ? 'any' : undefined}
						name="{name}{end}"
						value={given.get(`${name}${end}`) ?? ''}
					/>
				</label>
			{/each}
		</span>
	</fieldset>
{/snippet}

{#snippet select(name: string, label: string, choices: [string, string][])}
	<label class="label w-44">
		{label}
		<select class="field" {name} value={given.get(name) ?? ''} onchange={apply}>
			<option value="">{t.all}</option>
			{#each choices as [value, shown] (value)}<option {value}>{shown}</option>{/each}
		</select>
	</label>
{/snippet}

<!-- eslint-disable svelte/no-navigation-without-resolve -- `address` resolves -->
<div class="flex max-w-5xl flex-col gap-6 px-4 py-6 md:px-9 md:py-7">
	<h1>{t.title}</h1>

	<form bind:this={form} role="search" onsubmit={submit} class="flex flex-col gap-4">
		<div class="flex gap-2.5">
			<!-- svelte-ignore a11y_autofocus (this page is for typing something here) -->
			<input
				type="search"
				name="text"
				class="field !min-h-12 text-lg"
				aria-label={t.text}
				aria-describedby="hint"
				value={text}
				autofocus={!data.found}
			/>
			<button class="btn btn-primary">{t.submit}</button>
		</div>
		<p id="hint" class="hint max-w-prose">{t.hint}</p>
		<details open={wide.current}>
			<summary class="link min-h-11 content-center md:hidden">{t.filter}</summary>
			<div class="flex flex-wrap items-end gap-x-5 gap-y-3">
				{#if data.types.length}
					{@render select(
						'type',
						t.type,
						data.types.map(({ name }) => [name, name])
					)}
				{/if}
				{@render select(
					'status',
					t.status,
					STATUSES.map((status) => [status, i18n.t.status[status]])
				)}
				{@render select(
					'folder',
					t.folder,
					data.folders.map(({ path }) => [path, path.slice(1).replaceAll('/', ' / ')])
				)}
				{@render range('', t.filed, 'date', 'from', 'to')}
				{#each fields as { key, label, kind, options = [] } (key)}
					{#if kind === 'date' || kind === 'number'}
						{@render range(`f.${key}.`, label, kind, 'from', 'to')}
					{:else}
						{@render select(
							`f.${key}`,
							label,
							kind === 'boolean'
								? ['true', 'false'].map((value) => [value, i18n.t.types.yesNo(value)])
								: options.map((option) => [option, option])
						)}
					{/if}
				{/each}
				{#if data.found}<a class="btn" href={resolve('search')}>{t.clear}</a>{/if}
			</div>
		</details>
	</form>

	{#if data.found}
		{const { total, hits, years, pages } = $derived(data.found)}
		<p role="status" class="text-lg font-semibold">{total ? t.found(total) : t.none}</p>
		{#if !total}<p class="max-w-prose">{t.noneHint}</p>{/if}

		{#if years.length > 1}
			<nav aria-label={t.years} class="flex flex-wrap items-center gap-x-4 gap-y-1">
				<span class="text-muted">{t.years}:</span>
				{#each years.toReversed() as { period, count } (period)}
					<a
						class="link inline-flex min-h-8 items-center"
						href={address({ from: `${period}-01-01`, to: `${period}-12-31` })}
					>
						{period} ({count})
					</a>
				{/each}
			</nav>
		{/if}

		{#if hits.length}
			<ol class="divide-y divide-line border-y border-line">
				{#each hits as hit (hit.id)}
					<li class="flex flex-wrap items-start justify-between gap-x-6 gap-y-1 py-4">
						<div class="min-w-0 flex-1 basis-80">
							<h2>
								<a class="link break-words" href={resolve('/(app)/documents/[id]', { id: hit.id })}>
									{hit.title}
								</a>
							</h2>
							<p class="hint">
								{[
									hit.folder?.slice(1).replaceAll('/', ' / ') ?? i18n.t.nav.unfiled,
									hit.doc_type,
									extensionOf(hit.content_type ?? '').toUpperCase()
								]
									.filter(Boolean)
									.join(', ')}
							</p>
							{#if hit.snippet}
								<p class="mt-1.5 max-w-prose break-words">
									{#each highlight(hit.snippet, text) as part, i (i)}{#if part.match}<mark
												class="bg-amber-pale font-semibold text-ink"
											>
												{part.text}
											</mark>{:else}{part.text}{/if}{/each}
								</p>
							{/if}
						</div>
						<div class="flex items-center gap-4 pt-0.5">
							<StatusMark status={hit.status} />
							<span class="text-muted">{i18n.date(hit.updated_at)}</span>
						</div>
					</li>
				{/each}
			</ol>
		{/if}

		{#if pages > 1}
			<nav aria-label={t.pages} class="flex items-center gap-4">
				{#if data.page > 1}
					<a class="btn" href={address({ page: String(data.page - 1) })}>{t.previous}</a>
				{/if}
				<span class="text-muted">{t.page(data.page, pages)}</span>
				{#if data.page < pages}
					<a class="btn" href={address({ page: String(data.page + 1) })}>{t.next}</a>
				{/if}
			</nav>
		{/if}
	{/if}
</div>
