<script lang="ts">
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import type { RunStatus } from '#lib/workflow.ts';

	let { status }: { status: RunStatus } = $props();

	const COLORS: Record<RunStatus, string> = {
		running: 'text-glacier',
		waiting: 'text-amber',
		completed: 'text-glacier',
		failed: 'text-alarm',
		canceled: 'text-muted'
	};
	/** Told apart by shape as well as by color. */
	const SHAPES: Record<RunStatus, string> = {
		running: 'M3 1.5 9.5 5.5 3 9.5z',
		waiting: 'M3.2 1.5v8M7.8 1.5v8',
		completed: 'M1.5 5.8 4.3 8.5 9.5 2.5',
		failed: 'M2 2l7 7M9 2 2 9',
		canceled: 'M1.5 5.5h8'
	};
</script>

<span class="inline-flex items-center gap-2 font-medium {COLORS[status]}">
	<svg
		aria-hidden="true"
		class="shrink-0"
		width="11"
		height="11"
		viewBox="0 0 11 11"
		fill="none"
		stroke="currentColor"
		stroke-width="2"
	>
		<path d={SHAPES[status]} />
	</svg>
	{i18n.t.runs.status[status]}
</span>
