<script lang="ts">
	import { afterNavigate, goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import Gate from '#lib/components/Gate.svelte';
	import FolderStep from '#lib/components/setup/FolderStep.svelte';
	import PeopleStep from '#lib/components/setup/PeopleStep.svelte';
	import TypesStep from '#lib/components/setup/TypesStep.svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { GUIDE_STEPS } from '#lib/setup.ts';

	let { data } = $props();
	const t = $derived(i18n.t.setup);
	const words = $derived(t.steps[data.step]);
	const at = $derived(GUIDE_STEPS.indexOf(data.step));

	async function next() {
		await goto(resolve('/setup/[step]', { step: GUIDE_STEPS[at + 1] }), { refreshAll: true });
	}

	let heading = $state<HTMLElement>();
	// Every step is a page of its own, so start at its top, also when it is read out.
	afterNavigate(({ from }) => {
		if (from?.route.id?.startsWith('/setup')) heading?.focus();
	});
</script>

<!-- The account was the first step. -->
<Gate
	title={words.title}
	intro={words.intro}
	progress={t.progress(at + 2, GUIDE_STEPS.length + 1)}
	bind:heading
>
	{#key data.step}
		{#if data.step === 'people'}
			<PeopleStep me={data.me} directory={data.directory} {next} />
		{:else if data.step === 'folder'}
			<FolderStep me={data.me} directory={data.directory} folders={data.folders} {next} />
		{:else if data.step === 'types'}
			<TypesStep types={data.types} {next} />
		{:else}
			<ul class="flex list-disc flex-col gap-2 pl-5">
				{#each t.afterwards as hint (hint)}<li>{hint}</li>{/each}
			</ul>
			<a class="btn btn-primary" href={resolve('/(app)')}>{t.finish}</a>
		{/if}
	{/key}
</Gate>
