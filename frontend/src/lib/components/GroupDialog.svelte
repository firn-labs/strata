<script lang="ts">
	import { api, type Group, type User } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import Dialog from './Dialog.svelte';

	interface Props {
		/** The group to change; without one, a new one is created. */
		group?: Group;
		users: User[];
		onclose: () => void;
		ondone: () => Promise<void>;
	}
	let { group, users, onclose, ondone }: Props = $props();
	const t = $derived(i18n.t.users);

	// svelte-ignore state_referenced_locally (the dialog edits what it was opened with)
	const before = group;
	const fromSso = new Set(before?.members.filter((m) => m.from_sso).map((m) => m.user));
	// eslint-disable-next-line svelte/prefer-svelte-reactivity -- nothing on display depends on it
	const were = new Set(before?.members.filter((m) => !m.from_sso).map((m) => m.user));
	// svelte-ignore state_referenced_locally
	const people = users.filter((user) => !user.service);

	let name = $state(before?.name ?? '');
	let chosen = $state([...were]);
	let removing = $state(false);
	let created = false;

	async function submit() {
		try {
			if (removing && before) {
				await api.deleteGroup(before.name);
				return;
			}
			if (!before && !created) {
				await api.createGroup(name.trim());
				created = true;
			}
			for (const person of people) {
				const member = chosen.includes(person.name);
				if (member !== were.has(person.name)) {
					await api.setMember(name.trim(), person.name, member);
					if (member) were.add(person.name);
					else were.delete(person.name);
				}
			}
		} finally {
			await ondone();
		}
	}
</script>

<Dialog
	title={removing ? t.removeGroup : before ? t.membersOf(before.name) : t.createGroup}
	action={removing ? t.removeGroup : before ? i18n.t.save : t.createGroup}
	danger={removing}
	errors={{ 409: before ? t.groupInUse : t.exists }}
	{submit}
	{onclose}
>
	{#if removing}
		<p>{before?.name}: {t.members(before?.members.length ?? 0)}</p>
	{:else}
		{#if !before}
			<label class="label">
				{t.groupName}
				<input class="field" bind:value={name} maxlength="100" required />
			</label>
		{/if}
		<fieldset class="max-h-80 overflow-y-auto">
			<legend class="sr-only">{t.membersOf(name)}</legend>
			{#each people as person (person.name)}
				<label class="flex min-h-9 items-center gap-2.5 px-1">
					<input type="checkbox" class="check" value={person.name} bind:group={chosen} />
					<span>
						{person.display_name}
						{#if fromSso.has(person.name)}<span class="hint">({t.fromSso})</span>{/if}
					</span>
				</label>
			{/each}
		</fieldset>
	{/if}
	{#snippet extra()}
		{#if before && !removing}
			<button type="button" class="btn text-alarm" onclick={() => (removing = true)}>
				{t.removeGroup}
			</button>
		{/if}
	{/snippet}
</Dialog>
