<script lang="ts">
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import type { CallMethod, StepConfig } from '#lib/workflow.ts';
	import GapMenu from './GapMenu.svelte';
	import PairEditor from './PairEditor.svelte';
	import type { SettingsProps } from './settings.ts';

	type Config = Extract<StepConfig, { action: 'call' }>;
	let { config, known, kept, change }: SettingsProps<Config> = $props();
	const t = $derived(i18n.t.flows.call);

	const METHODS: CallMethod[] = ['get', 'post', 'put', 'patch', 'delete'];
	const connection = $derived(known.connections.find(({ name }) => name === config.connection));

	/** Names with a text each. Anything else can only come from an import. */
	const body = $derived.by((): Record<string, string> | undefined => {
		const body = config.body ?? {};
		const simple =
			typeof body === 'object' &&
			!Array.isArray(body) &&
			Object.values(body).every((value) => typeof value === 'string');
		return simple ? (body as Record<string, string>) : undefined;
	});
	const some = <T extends object>(pairs: T) => (Object.keys(pairs).length ? pairs : undefined);
</script>

{#if known.connections.length || config.connection}
	<label class="label">
		{t.connection}
		<select
			class="field"
			value={config.connection}
			onchange={(event) => change({ ...config, connection: event.currentTarget.value })}
		>
			<option value="">{i18n.t.flows.choose}</option>
			{#each known.connections as { name } (name)}<option value={name}>{name}</option>{/each}
			{#if config.connection && !connection}
				<option value={config.connection}>{i18n.t.flows.gone(config.connection)}</option>
			{/if}
		</select>
	</label>
{:else}
	<p>{t.none}</p>
{/if}
<label class="label">
	{t.method}
	<select
		class="field"
		value={config.method}
		onchange={(event) => change({ ...config, method: event.currentTarget.value as CallMethod })}
	>
		{#each METHODS as method (method)}<option value={method}>{t.methods[method]}</option>{/each}
	</select>
</label>
<div class="flex flex-col gap-2">
	<label class="label">
		<span>{t.path} <span class="hint">({i18n.t.optional})</span></span>
		<input
			class="field"
			value={config.path ?? ''}
			maxlength="2000"
			oninput={(event) => change({ ...config, path: event.currentTarget.value })}
		/>
		{#if connection}<span class="hint break-all">{t.pathHint(connection.url)}</span>{/if}
	</label>
	<div class="self-end">
		<GapMenu
			types={known.types}
			{kept}
			insert={(gap) => change({ ...config, path: (config.path || '/') + gap })}
		/>
	</div>
</div>
{#if config.method !== 'get'}
	{#if body}
		<PairEditor
			label={t.body}
			hint={t.bodyHint}
			names={t.key}
			values={t.value}
			add={t.add}
			pairs={body}
			gaps={{ types: known.types, kept }}
			change={(pairs) => change({ ...config, body: some(pairs) })}
		/>
	{:else}
		<p class="hint">{t.bodyOther}</p>
	{/if}
{/if}
<PairEditor
	label={t.save}
	hint={t.saveHint}
	names={t.saveName}
	values={t.savePlace}
	add={t.addSave}
	pairs={config.save ?? {}}
	change={(pairs) => change({ ...config, save: some(pairs) })}
/>
