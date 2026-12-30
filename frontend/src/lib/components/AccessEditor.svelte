<script lang="ts">
	import { grantKey, LEVELS, mayManage, toAccessList, toGrants, type Grant } from '#lib/access.ts';
	import type { AccessList, Directory, Identity, Level } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { notice } from '#lib/notice.svelte.ts';

	interface Props {
		/** The list set right here, if any. */
		access: AccessList | null;
		/** What applies without a list of its own, in words. */
		inherited: string;
		me: Identity;
		directory: Directory;
		nameOf: (user: string) => string;
		save: (access: AccessList | null) => Promise<void>;
	}
	let { access, inherited, me, directory, nameOf, save }: Props = $props();
	const t = $derived(i18n.t.access);

	const id = $props.id();
	// svelte-ignore state_referenced_locally (edited here until it is saved)
	let own = $state(access !== null);
	// svelte-ignore state_referenced_locally
	let grants = $state<Grant[]>(
		access ? toGrants(access) : [{ kind: 'user', name: me.user, level: 'manage' }]
	);
	let choice = $state('');
	let level = $state<Level>('edit');
	let busy = $state(false);
	let failure = $state('');

	const nameFor = (grant: Omit<Grant, 'level'>) =>
		grant.kind === 'anyone' ? t.anyone : grant.kind === 'user' ? nameOf(grant.name) : grant.name;

	const listed = $derived(new Set(grants.map(grantKey)));
	const candidates = $derived(
		(
			[
				{ kind: 'anyone', name: '' },
				...directory.groups.map((name) => ({ kind: 'group' as const, name })),
				...directory.users.map(({ name }) => ({ kind: 'user' as const, name }))
			] satisfies Omit<Grant, 'level'>[]
		).filter((candidate) => !listed.has(grantKey(candidate)))
	);

	// Administrators can always repair a list, others lock themselves out.
	const losing = $derived(own && !me.administrator && !mayManage(grants, me));

	function add() {
		const found = candidates.find((candidate) => grantKey(candidate) === choice);
		if (!found) return;
		grants.push({ ...found, level });
		choice = '';
	}

	async function onsubmit(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		failure = '';
		try {
			await save(own ? toAccessList(grants) : null);
			notice.show(t.saved);
		} catch (error) {
			failure = i18n.error(error);
		} finally {
			busy = false;
		}
	}
</script>

<form {onsubmit} class="flex flex-col gap-6">
	<fieldset class="flex flex-wrap gap-x-7 gap-y-1">
		<legend class="mb-2 text-lg font-bold">{t.who}</legend>
		<label class="flex min-h-9 items-center gap-2.5">
			<input type="radio" class="check" name="{id}-own" value={false} bind:group={own} />
			{inherited}
		</label>
		<label class="flex min-h-9 items-center gap-2.5">
			<input type="radio" class="check" name="{id}-own" value={true} bind:group={own} />
			{t.own}
		</label>
	</fieldset>

	{#if own}
		{#if grants.length}
			<table class="table">
				<thead>
					<tr>
						<th scope="col">{t.column.name}</th>
						<th scope="col" class="max-sm:hidden">{t.column.kind}</th>
						<th scope="col">{t.column.level}</th>
						<td></td>
					</tr>
				</thead>
				<tbody>
					{#each grants as grant, i (grantKey(grant))}
						<tr>
							<th scope="row"><span class="font-semibold break-words">{nameFor(grant)}</span></th>
							<td class="text-muted max-sm:hidden">{t.kind[grant.kind]}</td>
							<td>
								<select
									class="field max-w-56"
									aria-label={t.levelOf(nameFor(grant))}
									bind:value={grant.level}
								>
									{#each LEVELS as l (l)}<option value={l}>{i18n.t.level[l]}</option>{/each}
								</select>
							</td>
							<td class="text-right">
								<button
									type="button"
									class="btn"
									aria-label={t.removeName(nameFor(grant))}
									onclick={() => grants.splice(i, 1)}
								>
									{i18n.t.remove}
								</button>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		{:else}
			<p>{t.empty}</p>
		{/if}

		<div class="flex flex-wrap items-end gap-2.5">
			<label class="label min-w-56 flex-1 sm:max-w-xs">
				{t.add}
				<select class="field" bind:value={choice}>
					<option value=""></option>
					{#each ['anyone', 'group', 'user'] as const as kind (kind)}
						{const names = $derived(candidates.filter((candidate) => candidate.kind === kind))}
						{#if names.length}
							<optgroup label={t.kind[kind]}>
								{#each names as candidate (candidate.name)}
									<option value={grantKey(candidate)}>
										{nameFor(candidate)}{kind === 'user' && nameFor(candidate) !== candidate.name
											? ` (${candidate.name})`
											: ''}
									</option>
								{/each}
							</optgroup>
						{/if}
					{/each}
				</select>
			</label>
			<label class="label">
				{t.column.level}
				<select class="field" bind:value={level}>
					{#each LEVELS as l (l)}<option value={l}>{i18n.t.level[l]}</option>{/each}
				</select>
			</label>
			<button type="button" class="btn" disabled={!choice} onclick={add}>{t.addAction}</button>
		</div>

		<dl class="grid grid-cols-[max-content_1fr] gap-x-4 gap-y-1 text-[0.9375rem]">
			{#each LEVELS as l (l)}
				<dt class="font-semibold">{i18n.t.level[l]}</dt>
				<dd class="text-muted">{t.explain[l]}</dd>
			{/each}
		</dl>
	{/if}

	{#if losing}<p class="rounded-md bg-amber-pale px-3 py-2">{t.losing}</p>{/if}
	{#if failure}<p role="alert" class="rounded-md bg-alarm-pale px-3 py-2 text-alarm">
			{failure}
		</p>{/if}
	<button class="btn btn-primary self-start" disabled={busy}>
		{losing ? t.saveAnyway : t.save}
	</button>
</form>
