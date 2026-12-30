<script lang="ts">
	import { invalidate } from '$app/navigation';
	import type { Group, User } from '#lib/api.ts';
	import GroupDialog from '#lib/components/GroupDialog.svelte';
	import UserDialog from '#lib/components/UserDialog.svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';

	let { data } = $props();
	const t = $derived(i18n.t.users);

	let editing = $state<{ user?: User } | { group?: Group }>();

	/** Names also appear in lists and access rules, so everything is asked anew. */
	async function refresh() {
		await Promise.all([invalidate('strata:accounts'), invalidate('strata:folders')]);
	}

	function account(user: User): string {
		if (user.service) return t.service;
		if (user.disabled) return t.disabled;
		const state = user.administrator ? t.administrator : t.active;
		if (user.sso_subject) return `${state}, ${t.viaSso}`;
		return user.has_password ? state : `${state}, ${t.noSignIn}`;
	}
</script>

<svelte:head><title>{t.title} – Strata</title></svelte:head>

<div class="flex flex-col gap-5 px-4 py-6 md:px-9 md:py-7">
	<header class="flex flex-wrap items-center justify-between gap-4">
		<h1>{t.title}</h1>
		<button class="btn btn-primary" onclick={() => (editing = { user: undefined })}>
			{t.create}
		</button>
	</header>

	<table class="table">
		<thead>
			<tr>
				<th scope="col">{t.column.name}</th>
				<th scope="col" class="max-md:hidden">{t.column.groups}</th>
				<th scope="col">{t.column.account}</th>
				<td></td>
			</tr>
		</thead>
		<tbody>
			{#each data.users as user (user.name)}
				<tr>
					<th scope="row">
						<span class="font-semibold break-words">{user.display_name}</span>
						{#if user.display_name !== user.name}<span class="hint block">{user.name}</span>{/if}
					</th>
					<td class="max-md:hidden">{user.groups.join(', ')}</td>
					<td class={user.disabled || user.service ? 'text-muted' : ''}>{account(user)}</td>
					<td class="text-right">
						{#if !user.service}
							<button
								class="btn"
								aria-label={t.editTitle(user.display_name)}
								onclick={() => (editing = { user })}
							>
								{i18n.t.edit}
							</button>
						{/if}
					</td>
				</tr>
			{/each}
		</tbody>
	</table>
	<p class="max-w-prose text-muted">{t.note}</p>

	<div class="mt-3 flex flex-wrap items-center justify-between gap-3">
		<h2 class="text-xl">{t.groups}</h2>
		<button class="btn" onclick={() => (editing = { group: undefined })}>{t.createGroup}</button>
	</div>
	{#if data.groups.length}
		<ul class="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
			{#each data.groups as group (group.name)}
				{const members = $derived(new Set(group.members.map(({ user }) => user)).size)}
				<li>
					<button
						class="w-full rounded-md bg-frost px-4 py-3.5 text-left hover:bg-ice"
						onclick={() => (editing = { group })}
					>
						<span class="block font-semibold break-words underline underline-offset-2">
							{group.name}
						</span>
						<span class="text-muted">{t.members(members)}</span>
					</button>
				</li>
			{/each}
		</ul>
	{:else}
		<p class="text-muted">{t.noGroups}</p>
	{/if}
</div>

{#if editing && 'user' in editing}
	<UserDialog
		user={editing.user}
		groups={data.groups}
		sso={data.sso}
		onclose={() => (editing = undefined)}
		ondone={refresh}
	/>
{:else if editing}
	<GroupDialog
		group={(editing as { group?: Group }).group}
		users={data.users}
		onclose={() => (editing = undefined)}
		ondone={refresh}
	/>
{/if}
