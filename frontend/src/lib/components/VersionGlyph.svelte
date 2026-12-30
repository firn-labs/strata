<script lang="ts">
	const COLORS = ['#0f5c73', '#3c7f94', '#6ba0b1', '#8fb8c5', '#a9c9d3', '#bfd7df'];

	/** One layer per version, the newest on top. The count is written next to it. */
	let { versions }: { versions: number } = $props();

	const shown = $derived(COLORS.slice(0, versions));
</script>

<svg aria-hidden="true" class="shrink-0" width="26" height="26" viewBox="0 0 26 26">
	{#each shown as color, i (color)}
		<rect y={13.5 - 2 * shown.length + 4 * i} width="26" height="3" rx="1" fill={color} />
	{:else}
		<rect
			x="0.75"
			y="10"
			width="24.5"
			height="5"
			rx="1"
			fill="none"
			stroke="#7e959e"
			stroke-dasharray="3 2"
		/>
	{/each}
</svg>
