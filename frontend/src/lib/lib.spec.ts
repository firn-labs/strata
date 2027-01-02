import { describe, expect, it } from 'vitest';
import type { AccessList, DocumentType, Folder, Operations } from './api';
import { mayManage, toAccessList, toGrants } from './access';
import { contentTypeOf, downloadName, formatSize, previewKind, titleFrom } from './files';
import { buildTree, flatten, isWithin, parentPath, withAncestors } from './folders';
import { i18n, pickLocale } from './i18n/index.svelte';
import { layerHeights } from './layers';
import { localPath } from './navigation';
import { concerns } from './operations';
import { highlight, toCriteria } from './search';
import { TYPE_TEMPLATES, typeFrom, userNameFrom } from './setup';
import { keyFrom, missingFields } from './types';

describe('folders', () => {
	const folder = (path: string): Folder => ({ id: path, path, level: 'view', doc_types: [] });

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

describe('document types', () => {
	it('name their fields so that filters can use them', () => {
		expect(keyFrom(' Fällig am ', [])).toBe('faellig_am');
		expect(keyFrom('Größe (m²)', ['groesse_m'])).toBe('groesse_m_2');
		expect(keyFrom('Numéro', [])).toBe('numero');
		expect(keyFrom('№', [])).toBe('field');
	});

	it('know what is missing', () => {
		const field = { label: '', kind: 'text' as const };
		const fields = [
			{ ...field, key: 'a', required: true },
			{ ...field, key: 'b', required: true },
			{ ...field, key: 'c', required: false }
		];
		const missing = missingFields({ name: 'x', fields }, { a: '1', b: ' ' });
		expect(missing.map(({ key }) => key)).toEqual(['b']);
		expect(missingFields(undefined, {})).toEqual([]);
	});
});

describe('search', () => {
	const types: DocumentType[] = [
		{
			name: 'A "B" \\',
			fields: [{ key: 'amount', label: 'Amount', kind: 'number', required: false }]
		}
	];

	it('turns an address into criteria', () => {
		const params = new URLSearchParams({
			text: ' rent ',
			type: 'A "B" \\',
			'f.amount.from': '5',
			'f.amount.to': '5 OR status:draft',
			'f.other': 'ignored',
			from: '2026-03-01',
			to: '2026-03-31',
			status: ''
		});
		const criteria = toCriteria(params, types);
		expect(criteria.text).toBe('rent');
		expect(criteria.filter).toBe('type:"A \\"B\\" \\\\" AND meta.amount:>=5');
		expect(new Date(criteria.created_after!)).toEqual(new Date(2026, 2, 1));
		expect(new Date(criteria.created_before!)).toEqual(new Date(2026, 3, 1, 0, 0, 0, -1));
		expect(Object.values(toCriteria(new URLSearchParams('from=soon'), types))).toEqual(
			Array(5).fill(undefined)
		);
	});

	it('marks what was searched for', () => {
		const parts = highlight('The Annual\nreport (a+b)', '"annual report" a+b');
		expect(parts.filter(({ match }) => match).map(({ text }) => text)).toEqual([
			'Annual\nreport',
			'a+b'
		]);
		expect(highlight('x', '')).toEqual([{ text: 'x', match: false }]);
	});
});

it('writes values the way people do', () => {
	i18n.locale = 'de';
	expect(i18n.value('number', '1234567.50')).toBe('1.234.567,50');
	expect(i18n.value('number', 'many')).toBe('many');
	expect(i18n.value('date', '2026-12-30')).toBe('30.12.2026');
	expect(i18n.value('boolean', 'true')).toBe('Ja');
});

describe('first setup', () => {
	it('suggests user names the server accepts', () => {
		expect(userNameFrom('Jörg Müller-Groß')).toBe('joerg.mueller.gross');
		expect(userNameFrom(' Renée  ')).toBe('renee');
		expect(userNameFrom('李')).toBe('');
	});

	it('offers types in every language, with keys of their own', () => {
		for (const { locale } of i18n.choices) {
			i18n.locale = locale;
			for (const template of TYPE_TEMPLATES) {
				const { name, fields } = typeFrom(template, i18n.t.setup.templates);
				expect(name).toBeTruthy();
				expect(fields.every(({ label }) => label)).toBe(true);
				expect(new Set(fields.map(({ key }) => key)).size).toBe(fields.length);
				expect(fields.filter(({ required }) => required)).toHaveLength(1);
			}
		}
	});
});

describe('operations', () => {
	const well: Operations = {
		version: '0.7.0',
		database: { version: '18.1', bytes: 1 },
		storage: [{ name: 'local', files: 1, bytes: 1, free: 1e12, available: true }],
		documents: 1,
		backups: {
			directory: '/backups',
			schedule: { at: '02:30', time_zone: 'UTC', keep: 14 },
			count: 1,
			last: {
				name: 'strata-1',
				created_at: '2027-01-01T02:30:00Z',
				scheduled: true,
				documents: 1,
				bytes: 1,
				problems: 0
			},
			failure: null,
			unreadable: false
		},
		texts: { waiting: 3, failed: 0, empty: 2, unsupported: 1, recognition: true },
		mails: { configured: false, waiting: 0, failed: 0 },
		retention: { expired: 0 }
	};
	const noon = (day: number) => Date.parse(`2027-01-0${day}T12:00:00Z`);

	it('has nothing to say while all is well', () => {
		expect(concerns(well, '0.7.0', noon(1))).toEqual([]);
	});

	it('notices missing, old, and failed backups', () => {
		const backups = well.backups!;
		expect(concerns(well, '0.7.0', noon(4))).toEqual(['backupOld']);
		const byHand = { ...well, backups: { ...backups, schedule: null } };
		expect(concerns(byHand, '0.7.0', noon(4))).toEqual([]);
		const none = { ...well, backups: { ...backups, last: null } };
		expect(concerns(none, '0.7.0', noon(1))).toEqual(['noBackup']);
		const failure = { at: '2027-01-02T02:30:00Z', reason: 'disk full' };
		const failed = { ...well, backups: { ...backups, failure } };
		expect(concerns(failed, '0.7.0', noon(4))).toEqual(['backupFailed']);
	});

	it('notices an engine that is missing or of another version', () => {
		expect(concerns(well, null, noon(1))).toEqual(['engineMissing']);
		expect(concerns(well, '0.6.0', noon(1))).toEqual(['versionsDiffer']);
	});
});
