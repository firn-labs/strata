<script lang="ts">
	import type { Status } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';

	let { status }: { status: Status } = $props();

	const COLORS: Record<Status, string> = {
		draft: 'text-amber',
		in_use: 'text-glacier',
		archived: 'text-muted',
		deletable: 'text-alarm'
	};
</script>

<!-- Told apart by shape as well as by color. -->
<span class="inline-flex items-center gap-2 font-medium {COLORS[status]}">
	<svg aria-hidden="true" class="shrink-0" width="11" height="11" viewBox="0 0 11 11">
		{#if status === 'deletable'}
			<path d="M2 2l7 7M9 2 2 9" stroke="currentColor" stroke-width="2" />
		{:else}
			<rect
				x="1"
				y="1"
				width="9"
				height="9"
				rx={status === 'archived' ? 1 : 4.5}
				fill={status === 'draft' ? 'none' : 'currentColor'}
				stroke="currentColor"
				stroke-width="1.8"
			/>
		{/if}
	</svg>
	{i18n.t.status[status]}
</span>
