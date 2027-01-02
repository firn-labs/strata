<script lang="ts">
	import type { Snippet } from 'svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import Logo from './Logo.svelte';

	let {
		title,
		intro = '',
		progress = '',
		heading = $bindable(),
		children
	}: {
		title: string;
		intro?: string;
		/** Where this is among several steps. */
		progress?: string;
		heading?: HTMLElement;
		children: Snippet;
	} = $props();

	const LAYERS = [
		[34, '#dce9ed'],
		[70, '#c5dde4'],
		[22, '#9fc4d0'],
		[96, '#6ba0b1'],
		[48, '#3c7f94'],
		[130, '#0f5c73'],
		[60, '#0b4557']
	] as const;
</script>

<svelte:head><title>{title} – Strata</title></svelte:head>

<div class="flex min-h-screen">
	<main class="flex flex-1 flex-col items-center justify-center px-6 py-10">
		<div class="flex w-full max-w-sm flex-col gap-5">
			<Logo />
			<div class="mt-4">
				{#if progress}<p class="mb-1 text-sm text-muted">{progress}</p>{/if}
				<h1 bind:this={heading} tabindex="-1" class="outline-none">{title}</h1>
				{#if intro}<p class="mt-1.5 text-muted">{intro}</p>{/if}
			</div>
			{@render children()}
			<div class="mt-4 flex gap-4 text-sm">
				{#each i18n.choices as { locale, name } (locale)}
					<button
						lang={locale}
						aria-pressed={i18n.locale === locale}
						class={i18n.locale === locale ? 'font-semibold' : 'link'}
						onclick={() => i18n.choose(locale)}
					>
						{name}
					</button>
				{/each}
			</div>
		</div>
	</main>
	<div aria-hidden="true" class="hidden flex-1 flex-col gap-1 md:flex">
		{#each LAYERS as [weight, color] (color)}
			<div style:flex-grow={weight} style:background={color}></div>
		{/each}
	</div>
</div>
