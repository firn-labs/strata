<script lang="ts">
	import type { Exit, Known, Problem } from '#lib/flow.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { problemText, type Names } from '#lib/words.ts';
	import type { FlowNode } from '#lib/workflow.ts';
	import Icon from '../Icon.svelte';
	import ApprovalSettings from './ApprovalSettings.svelte';
	import ConditionSettings from './ConditionSettings.svelte';
	import type { Actions, Shown } from './editing.ts';
	import StepSettings from './StepSettings.svelte';
	import TriggerSettings from './TriggerSettings.svelte';

	interface Props {
		step: Shown;
		problems: Problem[];
		known: Known & Names;
		kept: string[];
		actions: Actions;
		titleOf: (id: string) => string;
		/** Without these, there is only something to read. */
		change?: (config: FlowNode['config']) => void;
		cut?: (to: string, exit: Exit) => void;
		remove?: () => void;
		onclose: () => void;
	}
	let { step, problems, known, kept, actions, titleOf, change, cut, remove, onclose }: Props =
		$props();
	const t = $derived(i18n.t.flows);
	const id = $props.id();

	let heading: HTMLElement;
	$effect(() => {
		// A dialog that closes right now still gives the focus back first.
		const timer = setTimeout(() => heading.focus());
		return () => clearTimeout(timer);
	});

	const set = (config: FlowNode['config']) => change?.(config);
</script>

<section
	aria-labelledby={id}
	class="fixed inset-0 z-30 flex flex-col gap-5 overflow-y-auto bg-white p-4 lg:static lg:z-auto lg:w-96 lg:shrink-0 lg:border-l lg:border-line lg:p-5"
>
	<header class="flex items-start justify-between gap-2">
		<h2 {id} bind:this={heading} tabindex="-1" class="pt-2 text-xl outline-none">{step.title}</h2>
		<button type="button" class="btn-icon" aria-label={i18n.t.close} onclick={onclose}>
			<Icon name="close" />
		</button>
	</header>
	{#if problems.length}
		<ul class="flex flex-col gap-1 rounded-md bg-amber-pale px-3 py-2">
			{#each problems as problem, i (i)}
				<li>{problemText(problem)}</li>
			{/each}
		</ul>
	{/if}
	<fieldset disabled={!change} class="flex min-w-0 flex-col gap-4">
		<legend class="sr-only">{t.node.settings}</legend>
		{#if step.node.kind === 'trigger'}
			<TriggerSettings config={step.node.config} {known} {kept} change={set} />
		{:else if step.node.kind === 'condition'}
			<ConditionSettings config={step.node.config} {known} {kept} change={set} />
		{:else if step.node.kind === 'approval'}
			<ApprovalSettings config={step.node.config} {known} {kept} change={set} />
		{:else}
			<StepSettings config={step.node.config} {known} {kept} change={set} />
		{/if}
	</fieldset>

	<div class="flex flex-col gap-3 border-t border-line pt-4">
		<h3 class="font-bold">{t.node.next}</h3>
		{#each step.exits as { exit, label, next } (exit)}
			<div role="group" aria-label={label || t.node.next} class="flex flex-col gap-1.5">
				{#if label}<p class="font-medium">{label}</p>{/if}
				<ul class="flex flex-col gap-1">
					{#each next as to (to)}
						<li class="flex items-center justify-between gap-2 rounded-md bg-frost pl-3">
							<button
								type="button"
								class="link min-h-11 min-w-0 text-left break-words"
								aria-label={t.node.goTo(titleOf(to))}
								onclick={() => actions.select(to)}
							>
								{titleOf(to)}
							</button>
							{#if cut}
								<button
									type="button"
									class="btn-icon"
									aria-label={t.node.cut(titleOf(to))}
									title={t.node.cut(titleOf(to))}
									onclick={() => cut(to, exit)}
								>
									<Icon name="close" />
								</button>
							{/if}
						</li>
					{:else}
						<li class="text-muted">{t.node.nothing}</li>
					{/each}
				</ul>
				{#if actions.add}
					<button
						type="button"
						class="btn self-start"
						onclick={() => actions.add?.(step.node.id, exit)}
					>
						<Icon name="plus" />
						{t.node.add}
					</button>
				{/if}
			</div>
		{/each}
	</div>
	{#if remove}
		<button type="button" class="btn self-start text-alarm" onclick={remove}>
			{t.node.remove}
		</button>
	{/if}
</section>
