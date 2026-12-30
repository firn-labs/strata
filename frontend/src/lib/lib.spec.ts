import { describe, expect, it } from 'vitest';
import type { AccessList, Folder } from './api';
import { mayManage, toAccessList, toGrants } from './access';
import { contentTypeOf, downloadName, formatSize, previewKind, titleFrom } from './files';
import { buildTree, flatten, isWithin, parentPath, withAncestors } from './folders';
import { pickLocale } from './i18n/index.svelte';
import { layerHeights } from './layers';
import { localPath } from './navigation';

describe('folders', () => {
	const folder = (path: string): Folder => ({ id: path, path, level: 'view' });

	it('builds a tree sorted the way people count', () => {
		const paths = ['/b', '/a', '/a/10', '/a/9', '/a b', '/a/9/x'];
		const tree = buildTree(paths.map(folder), 'en');
		expect(flatten(tree).map((node) => node.path)).toEqual([
			'/a',
			'/a/9',
			'/a/9/x',
			'/a/10',
			'/a b',
			'/b'
		]);
	});

	it('walks paths', () => {
		expect(withAncestors('/a/b/c')).toEqual(['/a/b/c', '/a/b', '/a']);
		expect(parentPath('/a')).toBeNull();
		expect(isWithin('/ab', '/a')).toBe(false);
		expect(isWithin('/a/b', '/a')).toBe(true);
	});
});

describe('access lists', () => {
	const list: AccessList = {
		view: ['anyone', { user: 'emil' }],
		edit: [{ group: 'sales' }],
		manage: [{ user: 'emil' }]
	};

	it('become one row per name, with the highest right', () => {
		expect(toGrants(list)).toEqual([
			{ kind: 'user', name: 'emil', level: 'manage' },
			{ kind: 'group', name: 'sales', level: 'edit' },
			{ kind: 'anyone', name: '', level: 'view' }
		]);
	});

	it('come back without redundant entries', () => {
		expect(toAccessList(toGrants(list))).toEqual({
			view: ['anyone'],
			edit: [{ group: 'sales' }],
			manage: [{ user: 'emil' }]
		});
	});

	it('tell who could still manage', () => {
		const me = { user: 'nora', display_name: 'Nora', groups: ['sales'], administrator: false };
		expect(mayManage(toGrants(list), me)).toBe(false);
		expect(mayManage([{ kind: 'group', name: 'sales', level: 'manage' }], me)).toBe(true);
	});
});

describe('files', () => {
	it('are named and typed sensibly', () => {
		expect(titleFrom('scan.2026.pdf')).toBe('scan.2026');
		expect(titleFrom('.env')).toBe('.env');
		expect(titleFrom('Offer No. 5')).toBe('Offer No. 5');
		expect(contentTypeOf({ name: 'README.md', type: '' })).toBe('text/markdown');
		expect(downloadName('Offer 1/2', 'application/pdf')).toBe('Offer 1 2.pdf');
		expect(downloadName('a.pdf', 'application/pdf')).toBe('a.pdf');
		expect(downloadName('Notes', 'text/plain; charset=utf-8')).toBe('Notes.txt');
	});

	it('are only previewed as what is safe to show', () => {
		expect(previewKind('application/pdf')).toBe('pdf');
		expect(previewKind('image/png')).toBe('image');
		expect(previewKind('image/tiff')).toBe('none');
		// As source text, never as a page.
		expect(previewKind('text/html')).toBe('text');
	});

	it('have readable sizes', () => {
		expect(formatSize(1_840_000, 'de')).toBe('1,8 MB');
		expect(formatSize(412_300, 'en')).toBe('412 kB');
	});
});

it('draws versions thicker the longer they were in force', () => {
	const now = new Date('2026-12-31T00:00:00Z');
	const [short, long, newest] = layerHeights(['2025-12-01', '2026-01-01', '2026-12-01'], now);
	expect(long).toBeGreaterThan(newest);
	expect(Math.abs(short - newest)).toBeLessThanOrEqual(1);
	expect(layerHeights([], now)).toEqual([]);
});

it('speaks the first language the browser and we have in common', () => {
	expect(pickLocale(null, ['fr-FR', 'de-AT', 'en'])).toBe('de');
	expect(pickLocale('en', ['de'])).toBe('en');
	expect(pickLocale('toString', ['fr'])).toBe('en');
});

it('leads back to pages of this site only', () => {
	expect(localPath('/documents/1?version=2')).toBe('/documents/1?version=2');
	for (const next of [
		null,
		'',
		'https://evil.example',
		'//evil.example',
		'/\\evil.example',
		'/\t/evil.example'
	]) {
		expect(localPath(next)).toBe('/');
	}
});
