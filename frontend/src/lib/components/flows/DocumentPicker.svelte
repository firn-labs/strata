<script lang="ts">
	import { api, type SearchHit } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';

	interface Props {
		/** The ID of the one that was chosen. */
		value: string;
		required: boolean;
	}
	let { value = $bindable(), required }: Props = $props();
	const t = $derived(i18n.t.flows.startDialog);
	const id = $props.id();

	let text = $state('');
	let hits = $state.raw<SearchHit[]>();
	let failure = $state('');
	let latest = 0;
	let timer: ReturnType<typeof setTimeout> | undefined;

	function search() {
		clearTimeout(timer);
		timer = setTimeout(async () => {
			const words = text.trim();
			const mine = ++latest;
			if (!words) return (hits = undefined);
			try {
				const found = await api.search({ text: words, limit: 8, offset: 0 });
				if (mine !== latest) return;
				hits = found.hits;
				failure = '';
				if (!hits.some((hit) => hit.id === value)) value = '';
			} catch (error) {
				failure = i18n.error(error);
			}
		}, 250);
	}
</script>

<fieldset class="flex flex-col gap-2">
	<legend class="mb-1 font-medium">{t.document}</legend>
	{#if !required}
		<label class="flex min-h-9 items-center gap-2.5">
			<input type="radio" class="check" name="{id}-document" value="" bind:group={value} />
			{t.without}
		</label>
	{/if}
	<label class="label">
		{t.search}
		<input class="field" type="search" bind:value={text} oninput={search} />
		<span class="hint">{t.searchHint}</span>
	</label>
	<div aria-live="polite">
		{#if failure}
			<p class="text-alarm">{failure}</p>
		{:else if hits?.length === 0}
			<p class="text-muted">{t.noHits}</p>
		{/if}
	</div>
	{#each hits ?? [] as hit (hit.id)}
		<label class="flex min-h-11 items-center gap-2.5 rounded-md px-2 has-checked:bg-ice">
			<input
				type="radio"
				class="check"
				name="{id}-document"
				value={hit.id}
				bind:group={value}
				{required}
			/>
			<span class="min-w-0 leading-tight">
				<span class="block break-words">{hit.title}</span>
				<span class="hint">
					{hit.folder?.slice(1).replaceAll('/', ' / ') ?? i18n.t.nav.unfiled}
				</span>
			</span>
		</label>
	{/each}
</fieldset>
