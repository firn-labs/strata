<script lang="ts">
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import Icon from '../Icon.svelte';
	import type { Actions, Shown } from './editing.ts';
	import StepFace from './StepFace.svelte';

	interface Props {
		steps: Shown[];
		selected: string | undefined;
		actions: Actions;
	}
	let { steps, selected, actions }: Props = $props();
	const t = $derived(i18n.t.flows);

	const numbers = $derived(new Map(steps.map(({ node }, i) => [node.id, i + 1])));
	const titles = $derived(new Map(steps.map(({ node, title }) => [node.id, title])));
</script>

<ol class="flex max-w-2xl flex-col gap-3">
	{#each steps as step, i (step.node.id)}
		<li class="flex gap-3">
			<span aria-hidden="true" class="w-6 shrink-0 pt-3 text-right text-muted">{i + 1}.</span>
			<div
				class="min-w-0 flex-1 rounded-lg border bg-white {step.node.id === selected
					? 'border-glacier shadow-[0_0_0_2px_var(--color-glacier)]'
					: 'border-line'}"
			>
				<button
					type="button"
					class="flex min-h-11 w-full items-start gap-2.5 rounded-t-lg px-3 py-2.5 text-left hover:bg-frost"
					aria-pressed={step.node.id === selected}
					data-step={step.node.id}
					onclick={() => actions.select(step.node.id)}
				>
					<StepFace {step} />
				</button>
				<ul class="border-t border-line px-3 py-1">
					{#each step.exits as { exit, label, next } (exit)}
						<li class="flex min-h-11 flex-wrap items-center gap-x-3">
							{#if label}<span class="font-semibold">{label}</span>{/if}
							{#each next as id (id)}
								<button
									type="button"
									class="link min-h-9 text-left"
									onclick={() => actions.select(id)}
								>
									→ {numbers.get(id)}. {titles.get(id)}
								</button>
							{:else}
								<span class="text-muted">{t.node.nothing}</span>
							{/each}
							{#if actions.add}
								<button
									type="button"
									class="btn-icon ml-auto"
									aria-label={t.node.addAfter(step.title, label)}
									title={t.node.add}
									onclick={() => actions.add?.(step.node.id, exit)}
								>
									<Icon name="plus" />
								</button>
							{/if}
						</li>
					{/each}
				</ul>
			</div>
		</li>
	{/each}
</ol>
