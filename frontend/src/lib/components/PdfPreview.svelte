<script lang="ts">
	import {
		getDocument,
		GlobalWorkerOptions,
		PasswordException,
		TextLayer,
		type PDFDocumentProxy
	} from 'pdfjs-dist';
	import workerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
	import type { Snippet } from 'svelte';
	import { asset } from '$app/paths';
	import { i18n } from '#lib/i18n/index.svelte.ts';

	let { data, message }: { data: Uint8Array<ArrayBuffer>; message: Snippet<[string]> } = $props();
	const t = $derived(i18n.t.preview);

	GlobalWorkerOptions.workerSrc = workerUrl;
	/** pdf.js wants whole folders; `asset` only knows the files in them. */
	const folder = (name: string) => `${asset(`pdfjs/${name}` as Parameters<typeof asset>[0])}/`;
	const RESOURCES = {
		cMapUrl: folder('cmaps'),
		iccUrl: folder('iccs'),
		standardFontDataUrl: folder('standard_fonts'),
		wasmUrl: folder('wasm')
	};

	let pdf = $state.raw<PDFDocumentProxy>();
	let page = $state(1);
	let problem = $state<'' | 'locked' | 'failed'>('');
	let width = $state(0);
	let canvas = $state<HTMLCanvasElement>();
	let text = $state<HTMLElement>();

	$effect(() => {
		pdf = undefined;
		page = 1;
		problem = '';
		// pdf.js takes the buffer away for its worker, so it gets a copy.
		const task = getDocument({ data: data.slice(), ...RESOURCES });
		let current = true;
		task.promise.then(
			(opened) => {
				if (current) pdf = opened;
			},
			(error) => {
				if (current) problem = error instanceof PasswordException ? 'locked' : 'failed';
			}
		);
		return () => {
			current = false;
			task.destroy();
		};
	});

	$effect(() => {
		if (!pdf || !canvas || !text || !width) return;
		return render(pdf, page, width, canvas, text);
	});

	/** Draw one page; returns how to stop. */
	function render(
		pdf: PDFDocumentProxy,
		number: number,
		width: number,
		canvas: HTMLCanvasElement,
		text: HTMLElement
	) {
		let stop = () => {};
		let current = true;
		(async () => {
			const page = await pdf.getPage(number);
			if (!current) return;
			const scale = width / page.getViewport({ scale: 1 }).width;
			const viewport = page.getViewport({ scale });
			const density = window.devicePixelRatio || 1;
			canvas.width = Math.floor(viewport.width * density);
			canvas.height = Math.floor(viewport.height * density);
			const drawing = page.render({
				canvas,
				viewport: page.getViewport({ scale: scale * density })
			});
			// Invisible text on top of the drawing, to select and to read aloud.
			text.replaceChildren();
			text.style.setProperty('--total-scale-factor', String(scale));
			const layer = new TextLayer({
				textContentSource: page.streamTextContent(),
				container: text,
				viewport
			});
			stop = () => {
				drawing.cancel();
				layer.cancel();
			};
			await Promise.all([drawing.promise, layer.render()]);
		})().catch((error) => {
			if (current) {
				console.error(error);
				problem = 'failed';
			}
		});
		return () => {
			current = false;
			stop();
		};
	}
</script>

{#if problem}
	{@render message(t[problem])}
{:else}
	<div class="flex flex-col gap-4">
		<div class="relative overflow-hidden border border-line bg-white" bind:clientWidth={width}>
			<canvas bind:this={canvas} class="block w-full" aria-hidden="true"></canvas>
			<div
				bind:this={text}
				class="text-layer"
				aria-label={pdf && t.page(page, pdf.numPages)}
				role="document"
			></div>
		</div>
		{#if pdf && pdf.numPages > 1}
			<div class="flex flex-wrap items-center justify-center gap-3">
				<button class="btn" disabled={page <= 1} onclick={() => page--}>{t.previous}</button>
				<span aria-live="polite">{t.page(page, pdf.numPages)}</span>
				<button class="btn" disabled={page >= pdf.numPages} onclick={() => page++}>{t.next}</button>
			</div>
		{/if}
	</div>
{/if}

<style>
	/* What pdf.js expects of its text layer, from its pdf_viewer.css. */
	.text-layer {
		position: absolute;
		inset: 0;
		overflow: clip;
		line-height: 1;
		text-align: initial;
		text-size-adjust: none;
		forced-color-adjust: none;
		transform-origin: 0 0;
		--min-font-size: 1;
		--text-scale-factor: calc(var(--total-scale-factor) * var(--min-font-size));
		--min-font-size-inv: calc(1 / var(--min-font-size));
	}

	.text-layer :global(:is(span, br)) {
		position: absolute;
		color: transparent;
		white-space: pre;
		cursor: text;
		transform-origin: 0% 0%;
	}

	.text-layer > :global(:not(.markedContent)),
	.text-layer :global(.markedContent span:not(.markedContent)) {
		z-index: 1;
		--font-height: 0;
		--scale-x: 1;
		--rotate: 0deg;
		font-size: calc(var(--text-scale-factor) * var(--font-height));
		transform: rotate(var(--rotate)) scaleX(var(--scale-x)) scale(var(--min-font-size-inv));
	}

	.text-layer :global(.markedContent) {
		display: contents;
	}

	.text-layer :global(::selection) {
		background: rgb(15 92 115 / 0.3);
	}
</style>
