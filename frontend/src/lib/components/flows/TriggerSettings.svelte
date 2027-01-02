<script lang="ts">
	import type { Status } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { timeZone } from '#lib/templates.ts';
	import type { TriggerConfig, Weekday } from '#lib/workflow.ts';
	import FolderSelect from './FolderSelect.svelte';
	import type { SettingsProps } from './settings.ts';

	let { config, known, change }: SettingsProps<TriggerConfig> = $props();
	const t = $derived(i18n.t.flows.trigger);
	const id = $props.id();

	const SOURCES: TriggerConfig['source'][] = ['status_changed', 'filed', 'manual', 'schedule'];
	const STATUSES: Status[] = ['draft', 'in_use', 'archived', 'deletable'];
	const ZONES = [...new Set([timeZone(), 'UTC', ...Intl.supportedValuesOf('timeZone')])];

	function choose(source: TriggerConfig['source']) {
		const place = {
			folder: 'folder' in config ? config.folder : undefined,
			doc_type: 'doc_type' in config ? config.doc_type : undefined
		};
		if (source === 'manual') change({ source });
		else if (source === 'filed') change({ source, ...place });
		else if (source === 'status_changed') change({ source, to: 'in_use', ...place });
		else change({ source, at: '08:00', time_zone: timeZone(), folder: place.folder });
	}

	/** Two ways to say which days; saying neither means all of them. */
	const days = $derived(
		config.source === 'schedule' && config.weekdays?.length
			? 'weekly'
			: config.source === 'schedule' && config.month_days?.length
				? 'monthly'
				: 'daily'
	);
	let each = $state(false);
	const about = $derived(
		each || (config.source === 'schedule' && !!(config.folder || config.filter))
	);

	function toggle<T>(list: T[] | undefined = [], item: T, order: readonly T[]): T[] {
		return order.filter((one) => (one === item) !== list.includes(one));
	}
	const MONTH = Array.from({ length: 31 }, (_, i) => i + 1);
	const WEEK = $derived(Object.keys(i18n.t.flows.weekdays) as Weekday[]);
</script>

{#snippet status(label: string, value: Status | undefined, set: (status?: Status) => void)}
	<label class="label min-w-32 flex-1">
		{label}
		<select
			class="field"
			value={value ?? ''}
			onchange={(event) => set((event.currentTarget.value || undefined) as Status | undefined)}
		>
			<option value="">{t.anyStatus}</option>
			{#each STATUSES as name (name)}<option value={name}>{i18n.t.status[name]}</option>{/each}
		</select>
	</label>
{/snippet}

<label class="label">
	{t.question}
	<select
		class="field"
		value={config.source}
		onchange={(event) => choose(event.currentTarget.value as TriggerConfig['source'])}
	>
		{#each SOURCES as source (source)}<option value={source}>{t[source]}</option>{/each}
	</select>
</label>

{#if config.source === 'manual'}
	<p class="hint">{t.manualHint}</p>
{:else if config.source === 'schedule'}
	<div class="flex flex-wrap gap-3">
		<label class="label w-32">
			{t.at}
			<input
				class="field"
				type="time"
				value={config.at}
				oninput={(event) => change({ ...config, at: event.currentTarget.value })}
			/>
		</label>
		<label class="label min-w-44 flex-1">
			{t.zone}
			<select
				class="field"
				value={config.time_zone}
				onchange={(event) => change({ ...config, time_zone: event.currentTarget.value })}
			>
				{#if !ZONES.includes(config.time_zone)}
					<option value={config.time_zone}>{config.time_zone}</option>
				{/if}
				{#each ZONES as zone (zone)}<option value={zone}>{zone}</option>{/each}
			</select>
		</label>
	</div>
	<label class="label">
		{t.days}
		<select
			class="field"
			value={days}
			onchange={(event) => {
				const chosen = event.currentTarget.value;
				change({
					...config,
					weekdays: chosen === 'weekly' ? ['monday'] : undefined,
					month_days: chosen === 'monthly' ? [1] : undefined
				});
			}}
		>
			{#each ['daily', 'weekly', 'monthly'] as const as name (name)}
				<option value={name}>{t[name]}</option>
			{/each}
		</select>
	</label>
	{#if days === 'weekly'}
		<div role="group" aria-label={t.weekly} class="grid grid-cols-2 gap-x-4">
			{#each WEEK as day (day)}
				<label class="flex min-h-9 items-center gap-2.5">
					<input
						type="checkbox"
						class="check"
						checked={config.weekdays?.includes(day)}
						onchange={() => change({ ...config, weekdays: toggle(config.weekdays, day, WEEK) })}
					/>
					{i18n.t.flows.weekdays[day]}
				</label>
			{/each}
		</div>
	{:else if days === 'monthly'}
		<div role="group" aria-label={t.monthly} class="grid grid-cols-5 gap-x-2">
			{#each MONTH as day (day)}
				<label class="flex min-h-9 items-center gap-1.5">
					<input
						type="checkbox"
						class="check"
						checked={config.month_days?.includes(day)}
						onchange={() =>
							change({ ...config, month_days: toggle(config.month_days, day, MONTH) })}
					/>
					{day}
				</label>
			{/each}
		</div>
		<p class="hint">{t.monthlyHint}</p>
	{/if}
	<fieldset>
		<legend class="mb-1 font-medium">{t.about}</legend>
		<label class="flex min-h-9 items-center gap-2.5">
			<input
				type="radio"
				class="check"
				name="{id}-about"
				checked={!about}
				onchange={() => {
					each = false;
					change({ ...config, folder: undefined, filter: undefined });
				}}
			/>
			{t.once}
		</label>
		<label class="flex min-h-9 items-center gap-2.5">
			<input
				type="radio"
				class="check"
				name="{id}-about"
				checked={about}
				onchange={() => (each = true)}
			/>
			{t.each}
		</label>
	</fieldset>
	{#if about}
		<FolderSelect
			label={t.folder}
			value={config.folder}
			folders={known.folders}
			any={config.filter ? t.anyFolder : undefined}
			change={(folder) => change({ ...config, folder })}
		/>
		<label class="label">
			<span>{t.filter} <span class="hint">({i18n.t.optional})</span></span>
			<input
				class="field"
				value={config.filter ?? ''}
				oninput={(event) => change({ ...config, filter: event.currentTarget.value })}
			/>
			<span class="hint">{t.filterHint}</span>
		</label>
	{/if}
{:else}
	{#if config.source === 'status_changed'}
		<div class="flex flex-wrap gap-3">
			{@render status(t.from, config.from, (from) => change({ ...config, from }))}
			{@render status(t.to, config.to, (to) => change({ ...config, to }))}
		</div>
	{/if}
	<FolderSelect
		label={t.folder}
		value={config.folder}
		folders={known.folders}
		any={t.anyFolder}
		change={(folder) => change({ ...config, folder })}
	/>
	{#if config.folder}
		<label class="flex min-h-9 items-center gap-2.5">
			<input
				type="checkbox"
				class="check"
				checked={config.subfolders ?? true}
				onchange={(event) =>
					change({ ...config, subfolders: event.currentTarget.checked ? undefined : false })}
			/>
			{t.subfolders}
		</label>
	{/if}
	<label class="label">
		{t.type}
		<select
			class="field"
			value={config.doc_type ?? ''}
			onchange={(event) => change({ ...config, doc_type: event.currentTarget.value })}
		>
			<option value="">{t.anyType}</option>
			{#each known.types as { name } (name)}<option value={name}>{name}</option>{/each}
			{#if config.doc_type && !known.types.some(({ name }) => name === config.doc_type)}
				<option value={config.doc_type}>{i18n.t.flows.gone(config.doc_type)}</option>
			{/if}
		</select>
	</label>
	{#if config.source === 'filed'}<p class="hint">{t.filedHint}</p>{/if}
{/if}
