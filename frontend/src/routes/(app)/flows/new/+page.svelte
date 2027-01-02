<script lang="ts">
	import FlowEditor from '#lib/components/flows/FlowEditor.svelte';

	let { data } = $props();
</script>

<FlowEditor draft={data.draft} known={data} me={data.me} />
