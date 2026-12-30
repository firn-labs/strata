<script lang="ts" module>
	const PATHS = {
		back: 'M12 4.5 6.5 10l5.5 5.5',
		chevron: 'M8 5.5 12.5 10 8 14.5',
		close: 'M5 5l10 10M15 5 5 15',
		form: 'M4 3h12v14H4zM7 7h6M7 10h6M7 13h3',
		folder: 'M2.5 5.5h5l1.7 2h8.3v8.5h-15z',
		menu: 'M3 5.5h14M3 10h14M3 14.5h14',
		people:
			'M7.5 4a3 3 0 1 1 0 6 3 3 0 0 1 0-6M2 16c.5-3 2.6-4.5 5.5-4.5S12.5 13 13 16M13 4.3a3 3 0 0 1 0 5.4M15 12c1.7.6 2.7 2 3 4',
		person:
			'M10 3.5a3.2 3.2 0 1 1 0 6.4 3.2 3.2 0 0 1 0-6.4M4 16.5c.6-3.2 3-4.8 6-4.8s5.4 1.6 6 4.8',
		search: 'M8.5 3a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11M12.5 12.5 17 17',
		tray: 'M3 11.5 5 4h10l2 7.5V16H3zM3 11.5h4l1 2h4l1-2h4',
		upload: 'M10 13V4M6.5 7.5 10 4l3.5 3.5M3.5 13v3h13v-3'
	};
	export type IconName = keyof typeof PATHS;
</script>

<script lang="ts">
	let { name, size = 18 }: { name: IconName; size?: number } = $props();
</script>

<svg
	aria-hidden="true"
	class="shrink-0"
	width={size}
	height={size}
	viewBox="0 0 20 20"
	fill="none"
	stroke="currentColor"
	stroke-width="1.6"
	stroke-linecap="round"
	stroke-linejoin="round"
>
	<path d={PATHS[name]} />
</svg>
