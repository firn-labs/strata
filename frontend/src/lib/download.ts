/** Save `content` as a JSON file, as after a click on a download. */
export function downloadJson(name: string, content: unknown) {
	const blob = new Blob([JSON.stringify(content, null, 2)], { type: 'application/json' });
	const url = URL.createObjectURL(blob);
	download(url, `${name.replace(/[^\p{L}\p{N} _-]+/gu, '_').trim() || 'flow'}.json`);
	URL.revokeObjectURL(url);
}

/** Save what is at `url`, as after a click on a download. */
export function download(url: string, name: string) {
	const link = document.createElement('a');
	link.href = url;
	link.download = name;
	link.click();
}
