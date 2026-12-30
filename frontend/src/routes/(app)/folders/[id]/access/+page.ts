import { api, ApiError, type FolderDetails } from '#lib/api.ts';
import { withAncestors } from '#lib/folders.ts';
import { required } from '#lib/load.ts';

export async function load({ fetch, params, parent, depends }) {
	depends('strata:access');
	const { folders } = await parent();
	const folder = await required(api.folder(params.id, fetch));
	// The folders above may be managed by others; then their lists stay unknown.
	const above = await required(
		Promise.all(
			withAncestors(folder.path)
				.slice(1)
				.map((path) => folders.find((f) => f.path === path))
				.filter((f) => f !== undefined)
				.map(({ id, path }) =>
					api.folder(id, fetch).catch((error): Pick<FolderDetails, 'id' | 'path'> => {
						if (error instanceof ApiError && [403, 404].includes(error.status)) return { id, path };
						throw error;
					})
				)
		)
	);
	return { folder, above };
}
