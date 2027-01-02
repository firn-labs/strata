/** Save `content` as a JSON file, as after a click on a download. */
export function downloadJson(name: string, content: unknown) {
	const blob = new Blob([JSON.stringify(content, null, 2)], { type: 'application/json' });
	const link = document.createElement('a');
	link.href = URL.createObjectURL(blob);
	link.download = `${name.replace(/[^\p{L}\p{N} _-]+/gu, '_').trim() || 'flow'}.json`;
	link.click();
	URL.revokeObjectURL(link.href);
}
