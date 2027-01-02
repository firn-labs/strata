<script lang="ts">
	import { i18n } from '#lib/i18n/index.svelte.ts';

	interface Props {
		items: { label: string; run: () => void; danger?: boolean }[];
		/** What is on the button, unless there is simply more. */
		label?: string;
	}
	let { items, label }: Props = $props();

	let open = $state(false);
	let root: HTMLElement;
	let button: HTMLButtonElement;

	function onkeydown(event: KeyboardEvent) {
		if (event.key === 'Escape' && open) {
			open = false;
			button.focus();
		}
	}
</script>

<svelte:window
	onclick={(event) => open && !root.contains(event.target as Node) && (open = false)}
/>

<!-- svelte-ignore a11y_no_static_element_interactions (only listens for Escape) -->
<div
	bind:this={root}
	class="relative"
	{onkeydown}
	onfocusout={(event) =>
		event.relatedTarget && !root.contains(event.relatedTarget as Node) && (open = false)}
>
	<button
		bind:this={button}
		type="button"
		class="btn"
		aria-expanded={open}
		onclick={() => (open = !open)}
	>
		{label ?? i18n.t.more}
		<span class="rotate-90">
			<svg
				aria-hidden="true"
				width="9"
				height="9"
				viewBox="0 0 9 9"
				fill="none"
				stroke="currentColor"
				stroke-width="1.6"
			>
				<path d="m3 1.5 3 3-3 3" />
			</svg>
		</span>
	</button>
	{#if open}
		<ul
			class="absolute right-0 z-20 mt-1 max-h-80 min-w-56 overflow-y-auto rounded-md border border-line bg-white p-1 shadow-lg"
		>
			{#each items as { label, run, danger } (label)}
				<li>
					<button
						type="button"
						class="min-h-11 w-full rounded px-3 text-left hover:bg-frost {danger
							? 'text-alarm'
							: ''}"
						onclick={() => {
							open = false;
							run();
						}}
					>
						{label}
					</button>
				</li>
			{/each}
		</ul>
	{/if}
</div>
