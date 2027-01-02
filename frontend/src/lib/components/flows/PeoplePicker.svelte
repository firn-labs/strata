<script lang="ts">
	import type { Directory } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import type { Somebody } from '#lib/workflow.ts';

	interface Props {
		label: string;
		hint?: string;
		value: Somebody[];
		directory: Directory;
		nameOf: (user: string) => string;
		change: (people: Somebody[]) => void;
	}
	let { label, hint, value, directory, nameOf, change }: Props = $props();
	const t = $derived(i18n.t.flows.people);

	const keyOf = (who: Somebody) => ('user' in who ? `user:${who.user}` : `group:${who.group}`);
	const shown = (who: Somebody) => ('user' in who ? nameOf(who.user) : who.group);

	const listed = $derived(new Set(value.map(keyOf)));
	const all = $derived({
		group: directory.groups.map((group) => ({ group })),
		user: directory.users.map(({ name }) => ({ user: name }))
	});
	let choice = $state('');

	function add() {
		const who = [...all.group, ...all.user].find((who) => keyOf(who) === choice);
		if (who) change([...value, who]);
		choice = '';
	}
</script>

<fieldset class="flex min-w-0 flex-col gap-2">
	<legend class="mb-1 font-medium">{label}</legend>
	{#if hint}<p class="hint">{hint}</p>{/if}
	{#if value.length}
		<ul class="flex flex-col gap-1">
			{#each value as who, i (keyOf(who))}
				<li class="flex items-center justify-between gap-2 rounded-md bg-frost pl-3">
					<span class="min-w-0 break-words">{shown(who)}</span>
					<button
						type="button"
						class="link min-h-11 shrink-0 px-3"
						aria-label={i18n.t.access.removeName(shown(who))}
						onclick={() => change(value.toSpliced(i, 1))}
					>
						{i18n.t.remove}
					</button>
				</li>
			{/each}
		</ul>
	{:else}
		<p class="text-muted">{t.none}</p>
	{/if}
	<div class="flex gap-2">
		<select class="field min-w-0 flex-1" aria-label="{label} {t.add}" bind:value={choice}>
			<option value="">{t.add}</option>
			{#each ['group', 'user'] as const as kind (kind)}
				{const left = $derived(all[kind].filter((who) => !listed.has(keyOf(who))))}
				{#if left.length}
					<optgroup label={i18n.t.access.kind[kind]}>
						{#each left as who (keyOf(who))}
							<option value={keyOf(who)}>{shown(who)}</option>
						{/each}
					</optgroup>
				{/if}
			{/each}
		</select>
		<button type="button" class="btn" disabled={!choice} onclick={add}>
			{i18n.t.access.addAction}
		</button>
	</div>
</fieldset>
