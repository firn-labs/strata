<script lang="ts">
	import { api, contentUrl } from '#lib/api.ts';
	import { downloadName, formatSize, previewKind } from '#lib/files.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';

	interface Props {
		id: string;
		title: string;
		version: number | null;
		contentType: string;
		size: number;
	}
	let { id, title, version, contentType, size }: Props = $props();
	const t = $derived(i18n.t);

	/** Beyond this, ask first: the whole file is loaded into the browser. */
	const LARGE = 50_000_000;
	const TEXT_LIMIT = 500_000;

	const kind = $derived(previewKind(contentType));
	const key = $derived(`${id}/${version}`);
	let insisted = $state('');
	const held = $derived(size > LARGE && kind !== 'text' && insisted !== key);

	type Loaded =
		| { kind: 'pdf'; data: Uint8Array<ArrayBuffer> }
		| { kind: 'image'; url: string }
		| { kind: 'text'; text: string; cut: boolean };
	let loaded = $state.raw<Loaded>();
	let failed = $state(false);

	$effect(() => {
		loaded = undefined;
		failed = false;
		if (version === null || kind === 'none' || held) return;
		const abort = new AbortController();
		let url = '';
		load(id, version, kind, abort.signal)
			.then((content) => {
				if (abort.signal.aborted) return;
				if (content.kind === 'image') url = content.url;
				loaded = content;
			})
			.catch(() => (failed = !abort.signal.aborted));
		return () => {
			abort.abort();
			if (url) URL.revokeObjectURL(url);
		};
	});

	async function load(
		id: string,
		version: number,
		kind: 'pdf' | 'image' | 'text',
		signal: AbortSignal
	): Promise<Loaded> {
		const response = await api.content(id, version, signal);
		if (kind === 'pdf') return { kind, data: new Uint8Array(await response.arrayBuffer()) };
		if (kind === 'image') return { kind, url: URL.createObjectURL(await response.blob()) };
		return { kind, ...(await beginning(response)) };
	}

	async function beginning(response: Response): Promise<{ text: string; cut: boolean }> {
		const reader = response.body!.pipeThrough(new TextDecoderStream()).getReader();
		let text = '';
		for (;;) {
			const { done, value } = await reader.read();
			if (done) return { text, cut: false };
			text += value;
			if (text.length > TEXT_LIMIT) {
				await reader.cancel();
				return { text: text.slice(0, TEXT_LIMIT), cut: true };
			}
		}
	}
</script>

{#snippet message(text: string)}
	<div class="flex flex-col items-center gap-4 rounded-lg bg-white px-6 py-12 text-center">
		<p>{text}</p>
		{#if held}
			<button class="btn" onclick={() => (insisted = key)}>{t.preview.showAnyway}</button>
		{/if}
		{#if version !== null}
			<!-- eslint-disable svelte/no-navigation-without-resolve -- the API, not a page -->
			<a class="btn" href={contentUrl(id, version)} download={downloadName(title, contentType)}>
				{t.document.download}
			</a>
			<!-- eslint-enable svelte/no-navigation-without-resolve -->
		{/if}
	</div>
{/snippet}

{#if version === null}
	{@render message(t.preview.empty)}
{:else if kind === 'none'}
	{@render message(t.preview.none)}
{:else if held}
	{@render message(t.preview.tooLarge(formatSize(size, i18n.locale)))}
{:else if failed}
	{@render message(t.preview.failed)}
{:else if !loaded}
	<p class="py-12 text-center text-muted" role="status">{t.loading}</p>
{:else if loaded.kind === 'pdf'}
	{#await import('./PdfPreview.svelte') then { default: PdfPreview }}
		<PdfPreview data={loaded.data} {message} />
	{:catch}
		{@render message(t.preview.failed)}
	{/await}
{:else if loaded.kind === 'image'}
	<img
		src={loaded.url}
		alt={title}
		class="mx-auto max-w-full bg-white"
		onerror={() => (failed = true)}
	/>
{:else}
	{#if loaded.cut}<p class="mb-3 rounded-md bg-amber-pale px-3 py-2">{t.preview.cut}</p>{/if}
	<pre
		class="border border-line bg-white p-5 font-mono text-sm break-words whitespace-pre-wrap">{loaded.text}</pre>
{/if}
