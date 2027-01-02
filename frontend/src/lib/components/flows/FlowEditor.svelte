<script lang="ts">
	import { tick } from 'svelte';
	import { beforeNavigate, goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { ApiError, type Identity } from '#lib/api.ts';
	import { downloadJson } from '#lib/download.ts';
	import {
		after,
		check,
		connect,
		create,
		disconnect,
		exits,
		fromEngine,
		inOrder,
		insert,
		kept,
		mayConnect,
		remove,
		startsByHand,
		tidy,
		type Exit,
		type FlowDraft,
		type Known,
		type NewNode,
		type Problem
	} from '#lib/flow.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { notice } from '#lib/notice.svelte.ts';
	import { describe, problemText, reason, type Names } from '#lib/words.ts';
	import { workflow, type Flow, type FlowNode } from '#lib/workflow.ts';
	import Dialog from '../Dialog.svelte';
	import Icon from '../Icon.svelte';
	import Menu from '../Menu.svelte';
	import AddStepDialog from './AddStepDialog.svelte';
	import type { Actions, Shown } from './editing.ts';
	import FlowAccessDialog from './FlowAccessDialog.svelte';
	import FlowCanvas from './FlowCanvas.svelte';
	import FlowList from './FlowList.svelte';
	import StartDialog from './StartDialog.svelte';
	import StepPanel from './StepPanel.svelte';

	interface Props {
		/** The flow as it was saved; a new one does not have that yet. */
		flow?: Flow;
		draft: FlowDraft;
		known: Known & Names;
		me: Identity;
	}
	let { flow, draft, known, me }: Props = $props();
	const t = $derived(i18n.t.flows);

	const copy = ({ name, nodes, edges }: FlowDraft): FlowDraft =>
		structuredClone({ name, nodes, edges });

	// svelte-ignore state_referenced_locally (what follows is edited here until it is saved)
	let base = $state.raw(flow);
	// svelte-ignore state_referenced_locally
	let edited = $state(copy($state.snapshot(draft) as FlowDraft));
	// svelte-ignore state_referenced_locally
	let saved = $state(flow ? JSON.stringify(copy(draft)) : '');
	/** Counts up when everything is replaced, so that no input keeps old text. */
	let edition = $state(0);

	const content = $derived(JSON.stringify(edited));
	const dirty = $derived(content !== saved);
	const mayEdit = $derived(base?.level !== 'run');

	/** What the engine said about exactly this content. */
	let refusal = $state.raw<{ content: string; problems: Problem[] }>();
	const problems = $derived([
		...check(edited, known),
		...(refusal?.content === content ? refusal.problems : [])
	]);
	const errors = $derived(problems.filter(({ warning }) => !warning));
	const warnings = $derived(problems.filter(({ warning }) => warning));

	const steps = $derived(
		inOrder(edited).map((node): Shown => {
			const own = problems.filter((problem) => problem.node === node.id);
			return {
				node,
				...describe(node, known),
				state: !own.length ? 'fine' : own.every((p) => p.warning) ? 'warning' : 'problem',
				exits: exits(node).map((exit) => ({
					exit,
					label: exit ? t.exit[exit] : '',
					next: after(edited, node.id, exit)
				}))
			};
		})
	);
	const titleOf = (id: string) => steps.find(({ node }) => node.id === id)?.title ?? id;

	// A diagram on a phone shows too little at once.
	let view = $state<'picture' | 'list'>(
		matchMedia('(min-width: 48rem)').matches ? 'picture' : 'list'
	);
	let selected = $state<string>();
	const shown = $derived(steps.find(({ node }) => node.id === selected));
	const nodeOf = (id: string) => edited.nodes.find((node) => node.id === id);

	let adding = $state<{ from: string; exit: Exit }>();
	type Open = 'start' | 'access' | 'remove' | Flow;
	let dialog = $state.raw<Open>();
	const close = () => (dialog = undefined);
	let busy = $state(false);
	let failure = $state('');
	let missing = $state<HTMLElement>();
	let editor: HTMLElement;

	const actions = $derived<Actions>({
		select: (id) => (selected = id),
		add: mayEdit ? (from, exit) => (adding = { from, exit }) : undefined,
		connect: mayEdit ? (from, to, exit) => connect(edited, from, to, exit) : undefined,
		mayConnect: (from, to, exit) => mayConnect(edited, from, to, exit)
	});

	const existing = $derived.by(() => {
		if (!adding) return [];
		const { from, exit } = adding;
		return steps
			.filter(({ node }) => mayConnect(edited, from, node.id, exit))
			.map(({ node, title, text }) => ({ id: node.id, title: `${title}: ${text}` }));
	});

	function add(what: NewNode) {
		const node = create(
			what,
			edited.nodes.map(({ id }) => id)
		);
		if (adding) insert(edited, node, adding.from, adding.exit);
		else edited.nodes.push(node);
		selected = node.id;
	}

	/** Close the side panel. Whoever uses the keyboard goes on where they were. */
	async function leave(id?: string) {
		selected = undefined;
		await tick();
		const steps = [...editor.querySelectorAll<HTMLElement>('[data-step]')];
		(steps.find(({ dataset }) => dataset.step === id) ?? steps[0])?.focus();
	}

	function open(version: Flow) {
		base = version;
		edited = copy(version);
		saved = JSON.stringify(edited);
		selected = undefined;
		edition++;
	}

	/** Returns whether it worked. What is wrong is shown where it belongs. */
	async function save(over = base?.version): Promise<boolean> {
		failure = '';
		if (errors.length) {
			missing?.focus();
			return false;
		}
		const now = { ...$state.snapshot(edited), name: edited.name.trim() } as FlowDraft;
		const sent = { ...now, nodes: tidy(now.nodes) };
		const before = content;
		busy = true;
		try {
			const result =
				base && over !== undefined
					? await workflow.updateFlow(base.id, { ...sent, owner: base.owner, version: over })
					: await workflow.createFlow(sent);
			const created = !base;
			base = result;
			// Somebody may have gone on typing in the meantime.
			saved = before;
			notice.show(t.editor.saved);
			if (created) await goto(resolve('/(app)/flows/[id]', { id: result.id }), { replace: true });
			return true;
		} catch (error) {
			if (error instanceof ApiError && error.status === 409 && base) {
				dialog = await workflow.flow(base.id);
			} else if (error instanceof ApiError && error.problems.length) {
				refusal = { content: before, problems: fromEngine(error.problems) };
			} else {
				failure = i18n.error(error);
			}
			return false;
		} finally {
			busy = false;
		}
	}

	/** Do something with the flow as it is saved. */
	async function change(what: () => Promise<Flow>, done: string) {
		busy = true;
		failure = '';
		try {
			base = await what();
			notice.show(done);
		} catch (error) {
			failure = i18n.error(error);
		} finally {
			busy = false;
		}
	}

	async function toggle() {
		const enabled = !base?.enabled;
		if (enabled && dirty && !(await save())) return;
		const { id } = base!;
		await change(
			() => workflow.setFlowEnabled(id, enabled),
			enabled ? t.editor.turnedOn : t.editor.turnedOff
		);
	}

	const byHand = $derived(!!base?.enabled && startsByHand(base));
	const menu = $derived.by(() => {
		if (!base) return [];
		const { id, name } = base;
		const exported = async () => downloadJson(name, await workflow.exportFlows(id));
		const items: { label: string; run: () => void; danger?: boolean }[] = [];
		if (mayEdit) items.push({ label: t.editor.access, run: () => (dialog = 'access') });
		items.push({
			label: t.editor.export,
			run: () => exported().catch((error) => (failure = i18n.error(error)))
		});
		if (mayEdit) {
			items.push({ label: t.editor.remove, run: () => (dialog = 'remove'), danger: true });
		}
		return items;
	});

	let leaving = false;
	beforeNavigate((navigation) => {
		if (!dirty || leaving || !mayEdit || navigation.to?.url.pathname === location.pathname) return;
		// The browser asks in its own words when leaving for good.
		if (navigation.willUnload || !confirm(t.editor.leave)) navigation.cancel();
	});
</script>

<svelte:head><title>{edited.name || t.editor.newTitle} – Strata</title></svelte:head>

<div bind:this={editor} class="flex min-h-0 flex-1 flex-col lg:h-screen lg:flex-none">
	<header class="flex flex-col gap-3 border-b border-line px-4 py-4 md:px-7">
		<h1 class="sr-only">{edited.name || t.editor.newTitle}</h1>
		<div class="flex flex-wrap items-center gap-3">
			<a class="btn-icon bg-ice" href={resolve('flows')} aria-label={t.title}>
				<Icon name="back" size={20} />
			</a>
			<input
				class="field min-w-48 flex-1 !text-lg font-bold lg:max-w-lg"
				aria-label={t.editor.name}
				placeholder={t.editor.name}
				maxlength="200"
				disabled={!mayEdit}
				bind:value={edited.name}
			/>
			<span class="flex gap-x-2 text-sm">
				{#if base}
					<span class="font-semibold {base.enabled ? 'text-glacier' : 'text-muted'}">
						{base.enabled ? t.on : t.off}
					</span>
				{/if}
				{#if dirty && mayEdit}<span class="text-muted">{t.editor.unsaved}</span>{/if}
			</span>
			<div class="ml-auto flex flex-wrap gap-2">
				{#if byHand}
					<button class="btn" disabled={dirty && mayEdit} onclick={() => (dialog = 'start')}>
						{t.editor.start}
					</button>
				{/if}
				{#if base}
					<a class="btn" href={resolve('/(app)/flows/[id]/runs', { id: base.id })}>
						{t.editor.runs}
					</a>
				{/if}
				{#if mayEdit}
					{#if base}
						<button class="btn" disabled={busy} onclick={toggle}>
							{base.enabled ? t.editor.turnOff : dirty ? t.editor.saveAndTurnOn : t.editor.turnOn}
						</button>
					{/if}
					<button class="btn btn-primary" disabled={busy || !dirty} onclick={() => save()}>
						{t.editor.save}
					</button>
				{/if}
				{#if menu.length}<Menu items={menu} />{/if}
			</div>
		</div>

		{#if failure}
			<p role="alert" class="rounded-md bg-alarm-pale px-3 py-2 text-alarm">{failure}</p>
		{/if}
		{#if base?.trigger_problem}
			<p class="rounded-md bg-amber-pale px-3 py-2">
				{t.editor.triggerProblem(i18n.moment(base.trigger_problem.at))}
				{reason(base.trigger_problem.reason, known)}
			</p>
		{/if}
		{#if mayEdit && problems.length}
			<div
				bind:this={missing}
				tabindex="-1"
				role="group"
				aria-labelledby="problems"
				class="max-h-32 overflow-y-auto rounded-md bg-amber-pale px-3 py-2"
			>
				<p id="problems" class="font-semibold">
					{errors.length ? t.editor.problems(errors.length) : t.editor.hints}
				</p>
				<ul>
					{#each errors.length ? errors : warnings as problem, i (i)}
						<li>
							{#if problem.node && nodeOf(problem.node)}
								<button class="link text-left" onclick={() => (selected = problem.node)}>
									{titleOf(problem.node)}
								</button>:
							{/if}
							{problemText(problem)}
						</li>
					{/each}
				</ul>
			</div>
		{/if}
		<div class="flex flex-wrap items-center justify-between gap-x-6 gap-y-2">
			<p class="max-w-prose text-sm text-muted">
				{#if !mayEdit}
					{t.editor.readOnly}
				{:else if !base}
					{t.editor.rightsNew}
				{:else if base.responsible === me.user}
					{t.editor.rightsOwn}
				{:else}
					{base.responsible
						? t.editor.rights(known.nameOf(base.responsible))
						: t.editor.rightsNobody}
					<button
						class="link"
						disabled={busy}
						onclick={() => change(() => workflow.takeOverFlow(base!.id), t.editor.takenOver)}
					>
						{t.editor.takeOver}
					</button>
				{/if}
			</p>
			<div class="flex flex-wrap items-center gap-3">
				{#if mayEdit}
					<button
						class="link min-h-9 text-sm"
						onclick={() => {
							adding = undefined;
							add('trigger');
						}}
					>
						{t.node.addStart}
					</button>
				{/if}
				<div role="group" aria-label={t.editor.view} class="flex rounded-md border border-edge">
					{#each ['picture', 'list'] as const as choice (choice)}
						<button
							class="min-h-9 px-3.5 text-sm font-medium first:rounded-l last:rounded-r {view ===
							choice
								? 'bg-glacier text-white'
								: 'hover:bg-ice'}"
							aria-pressed={view === choice}
							onclick={() => (view = choice)}
						>
							{t.editor[choice]}
						</button>
					{/each}
				</div>
			</div>
		</div>
	</header>

	<div class="flex min-h-0 flex-1">
		<div class="min-w-0 flex-1 {view === 'list' ? 'overflow-y-auto bg-frost p-4 md:p-7' : ''}">
			{#if view === 'picture'}
				<div class="h-[65vh] lg:h-full">
					<FlowCanvas {steps} edges={edited.edges} {selected} {actions} />
				</div>
			{:else}
				<FlowList {steps} {selected} {actions} />
			{/if}
		</div>
		{#if shown}
			{#key `${edition} ${shown.node.id}`}
				<StepPanel
					step={shown}
					problems={problems.filter(({ node }) => node === shown.node.id)}
					{known}
					kept={kept(edited)}
					{actions}
					{titleOf}
					change={mayEdit
						? (config) => {
								const node = nodeOf(shown.node.id);
								if (node) node.config = config as FlowNode['config'];
							}
						: undefined}
					cut={mayEdit ? (to, exit) => disconnect(edited, shown.node.id, to, exit) : undefined}
					remove={mayEdit
						? () => {
								const { id } = shown.node;
								remove(edited, id);
								leave();
							}
						: undefined}
					onclose={() => leave(shown.node.id)}
				/>
			{/key}
		{/if}
	</div>
</div>

{#if adding}
	{const { from, exit } = $derived(adding)}
	<AddStepDialog
		{existing}
		{add}
		connect={(to) => connect(edited, from, to, exit)}
		onclose={() => (adding = undefined)}
	/>
{/if}
{#if base && dialog === 'start'}
	<StartDialog flows={[base]} names={known} onclose={close} />
{:else if base && dialog === 'access'}
	<FlowAccessDialog
		flow={base}
		{me}
		directory={known.directory}
		nameOf={known.nameOf}
		onclose={close}
		ondone={(flow) => (base = flow)}
	/>
{:else if base && dialog === 'remove'}
	{const { id, name } = $derived(base)}
	<Dialog
		title={t.editor.remove}
		action={t.editor.remove}
		danger
		submit={async () => {
			await workflow.deleteFlow(id);
			leaving = true;
			await goto(resolve('flows'));
		}}
		onclose={close}
	>
		<p>{t.editor.removeText(name)}</p>
	</Dialog>
{:else if typeof dialog === 'object'}
	{const other = $derived(dialog)}
	<Dialog
		title={t.editor.conflict}
		action={t.editor.conflictLoad}
		submit={async () => open(other)}
		onclose={() => dialog === other && close()}
	>
		<p>{t.editor.conflictText(known.nameOf(other.saved_by))}</p>
		{#snippet extra()}
			<button
				type="button"
				class="btn"
				onclick={() => {
					const { version } = other;
					close();
					save(version);
				}}
			>
				{t.editor.conflictSave}
			</button>
		{/snippet}
	</Dialog>
{/if}
