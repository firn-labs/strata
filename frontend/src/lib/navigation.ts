/** Where to go after signing in: never to another website. */
export function localPath(next: string | null): string {
	return next && /^\/(?![/\\])[^\t\r\n]*$/.test(next) ? next : '/';
}
