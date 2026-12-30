<script lang="ts">
	import { SvelteSet } from 'svelte/reactivity';
	import { resolve } from '$app/paths';
	import {
		carriesDocument,
		carriesFiles,
		droppedDocument,
		droppedFiles
	} from '#lib/filing.svelte.ts';
	import { flatten, isWithin, mayFile, type FolderNode } from '#lib/folders.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import Icon from './Icon.svelte';

	interface Props {
		nodes: FolderNode[];
		/** ID of the folder on display. */
		current: string | undefined;
		/** A document was dropped on a folder. */
		onrefile: (document: { id: string; title: string }, folder: FolderNode) => void;
		/** Files were dropped on a folder. */
		onfile: (folder: FolderNode, files: File[], skippedFolders: boolean) => void;
	}
	let { nodes, current, onrefile, onfile }: Props = $props();

	const STORED = 'strata.open-folders';
	const opened = new SvelteSet<string>(JSON.parse(localStorage.getItem(STORED) ?? '[]'));
	let target = $state<string>();

	// Show where we are, also when we got here by a link.
	$effect(() => {
		const path = flatten(nodes).find((node) => node.id === current)?.path;
		if (!path) return;
		for (const node of flatten(nodes)) {
			if (node.path !== path && isWithin(path, node.path)) opened.add(node.id);
		}
	});

	function toggle(id: string) {
		if (!opened.delete(id)) opened.add(id);
		localStorage.setItem(STORED, JSON.stringify([...opened]));
	}

	function ondragover(event: DragEvent, node: FolderNode) {
		if (!mayFile(node) || !(carriesFiles(event) || carriesDocument(event))) return;
		event.preventDefault();
		target = node.id;
	}

	function ondrop(event: DragEvent, node: FolderNode) {
		target = undefined;
		if (!mayFile(node)) return;
		if (carriesDocument(event)) {
			event.preventDefault();
			onrefile(droppedDocument(event), node);
		} else if (carriesFiles(event)) {
			event.preventDefault();
			const { files, folders } = droppedFiles(event);
			onfile(node, files, folders);
		}
	}
</script>

{#snippet level(list: FolderNode[], depth: number)}
	<ul>
		{#each list as node (node.id)}
			{const active = $derived(node.id === current)}
			{const open = $derived(opened.has(node.id))}
			<li>
				<div
					role="group"
					class="flex min-h-10 items-center rounded-md {target === node.id
						? 'bg-glacier text-white'
						: active
							? 'bg-white font-semibold'
							: 'hover:bg-white/60'}"
					style:padding-left="{depth * 1.125}rem"
					ondragover={(event) => ondragover(event, node)}
					ondragleave={() => (target = undefined)}
					ondrop={(event) => ondrop(event, node)}
				>
					{#if node.children.length}
						<button
							class="flex h-10 w-7 shrink-0 items-center justify-center"
							aria-expanded={open}
							aria-label={open ? i18n.t.nav.collapse(node.name) : i18n.t.nav.expand(node.name)}
							onclick={() => toggle(node.id)}
						>
							<span class={open ? 'rotate-90' : ''}><Icon name="chevron" size={16} /></span>
						</button>
					{:else}
						<span class="w-7 shrink-0"></span>
					{/if}
					<a
						href={resolve('/(app)/folders/[id]', { id: node.id })}
						aria-current={active ? 'page' : undefined}
						draggable="false"
						class="flex min-h-10 min-w-0 flex-1 items-center gap-2 pr-2 {node.level === null &&
						target !== node.id
							? 'text-muted'
							: ''}"
					>
						<span class={active ? 'text-glacier' : ''}><Icon name="folder" /></span>
						<span class="min-w-0 break-words">{node.name}</span>
					</a>
				</div>
				{#if open && node.children.length}{@render level(node.children, depth + 1)}{/if}
			</li>
		{/each}
	</ul>
{/snippet}

{@render level(nodes, 0)}
