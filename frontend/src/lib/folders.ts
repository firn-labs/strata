import type { Folder } from './api';

export interface FolderNode extends Folder {
	name: string;
	children: FolderNode[];
}

/** `/a/b` → `b` */
export function folderName(path: string): string {
	return path.slice(path.lastIndexOf('/') + 1);
}

/** `/a/b` → `/a`; `null` at the top level. */
export function parentPath(path: string): string | null {
	return path.slice(0, path.lastIndexOf('/')) || null;
}

/** `/a/b` → `/a/b`, `/a` */
export function withAncestors(path: string): string[] {
	const paths: string[] = [];
	for (let at: string | null = path; at !== null; at = parentPath(at)) paths.push(at);
	return paths;
}

export function isWithin(path: string, folder: string): boolean {
	return path === folder || path.startsWith(`${folder}/`);
}

export function buildTree(folders: Folder[], locale: string): FolderNode[] {
	const nodes = new Map<string, FolderNode>(
		folders.map((folder) => [
			folder.path,
			{ ...folder, name: folderName(folder.path), children: [] }
		])
	);
	const roots: FolderNode[] = [];
	for (const node of nodes.values()) {
		const parent = nodes.get(parentPath(node.path) ?? '');
		(parent?.children ?? roots).push(node);
	}
	const { compare } = new Intl.Collator(locale, { numeric: true });
	const sort = (list: FolderNode[]) => {
		list.sort((a, b) => compare(a.name, b.name));
		list.forEach((node) => sort(node.children));
	};
	sort(roots);
	return roots;
}

/** The tree from top to bottom, each folder before those in it. */
export function flatten(nodes: FolderNode[]): FolderNode[] {
	return nodes.flatMap((node) => [node, ...flatten(node.children)]);
}

export function mayFile(folder: Folder): boolean {
	return folder.level === 'edit' || folder.level === 'manage';
}
