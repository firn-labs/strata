<script lang="ts" module>
	const PATHS = {
		back: 'M12 4.5 6.5 10l5.5 5.5',
		approval: 'M4 10.5 8 14.5 16 5.5',
		bell: 'M5 14V9a5 5 0 0 1 10 0v5l1.5 1.5h-13zM8.5 17.8h3',
		chevron: 'M8 5.5 12.5 10 8 14.5',
		close: 'M5 5l10 10M15 5 5 15',
		condition: 'M10 2.5 17.5 10 10 17.5 2.5 10z',
		cycle:
			'M15.8 8A6.1 6.1 0 0 0 4.6 7M4.2 12a6.1 6.1 0 0 0 11.2 1M4.5 3.3V7h3.7M15.5 16.7V13h-3.7',
		flow: 'M7 3h6v4H7zM2.5 13h6v4h-6zM11.5 13h6v4h-6zM10 7v3M5.5 13v-3h9v3',
		form: 'M4 3h12v14H4zM7 7h6M7 10h6M7 13h3',
		folder: 'M2.5 5.5h5l1.7 2h8.3v8.5h-15z',
		menu: 'M3 5.5h14M3 10h14M3 14.5h14',
		people:
			'M7.5 4a3 3 0 1 1 0 6 3 3 0 0 1 0-6M2 16c.5-3 2.6-4.5 5.5-4.5S12.5 13 13 16M13 4.3a3 3 0 0 1 0 5.4M15 12c1.7.6 2.7 2 3 4',
		person:
			'M10 3.5a3.2 3.2 0 1 1 0 6.4 3.2 3.2 0 0 1 0-6.4M4 16.5c.6-3.2 3-4.8 6-4.8s5.4 1.6 6 4.8',
		plug: 'M7 2.5v4M13 2.5v4M5 6.5h10v3a5 5 0 0 1-10 0zM10 14.5v3',
		plus: 'M10 4.5v11M4.5 10h11',
		pulse: 'M2.5 10.5h3.5l2.5-6 3 11 2.5-5h3.5',
		search: 'M8.5 3a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11M12.5 12.5 17 17',
		start: 'M6.5 4.5v11l9-5.5z',
		tray: 'M3 11.5 5 4h10l2 7.5V16H3zM3 11.5h4l1 2h4l1-2h4',
		upload: 'M10 13V4M6.5 7.5 10 4l3.5 3.5M3.5 13v3h13v-3',
		warning: 'M10 3.5 17.5 16.5h-15zM10 8.5v3.2M10 14v.1'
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
