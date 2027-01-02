import { describe as group, expect, it, vi } from 'vitest';
import { i18n } from './i18n/index.svelte';
import { describe, outcome, reason, type Names } from './words';
import type { FlowNode, RunStep, StepOutcome } from './workflow';

vi.stubGlobal('localStorage', { getItem: () => null, setItem: () => {} });
i18n.choose('de');

const names: Names = {
	nameOf: (user) => ({ nora: 'Nora Berg' })[user] ?? user,
	types: [
		{
			name: 'Rechnung',
			fields: [
				{ key: 'amount', label: 'Betrag', kind: 'number', required: true },
				{ key: 'paid', label: 'Bezahlt', kind: 'boolean', required: false }
			]
		}
	]
};
const text = (config: FlowNode['config']) => describe({ config } as FlowNode, names).text;

group('flows in words', () => {
	it('uses names instead of keys', () => {
		const amount = { field: 'meta.amount', operator: 'greater_than', value: 1000 } as const;
		expect(text(amount)).toBe('Betrag ist größer als 1.000?');
		expect(text({ field: 'status', operator: 'equals', value: 'draft' })).toBe(
			'Status ist Entwurf?'
		);
		expect(
			text({ action: 'set_metadata', values: { paid: 'true', x: '{{title}}', y: null } })
		).toBe('Bezahlt: Ja, x: [Titel], y: leer');
		const assignees = [{ user: 'nora' }, { group: 'Buchhaltung' }];
		expect(text({ assignees, due_days: 3 })).toBe(
			'von Nora Berg oder Buchhaltung · innerhalb von 3 Tagen'
		);
	});

	it('says what is still open', () => {
		expect(text({ action: 'move', folder: '' })).toBe('noch offen');
		expect(text({ assignees: [] })).toBe('noch offen');
		expect(text({ field: '', operator: 'equals', value: '' })).toBe('noch offen');
	});

	it('tells when a schedule runs', () => {
		const schedule = { source: 'schedule', at: '07:30', time_zone: 'Europe/Berlin' } as const;
		expect(text(schedule)).toBe('Jeden Tag, 07:30 Uhr');
		expect(text({ ...schedule, month_days: [1, 15], folder: '/a/b' })).toBe(
			'am 1., 15. des Monats, 07:30 Uhr · für jedes Dokument in a / b'
		);
	});
});

group('runs in words', () => {
	const step = (outcome: StepOutcome, config: unknown = {}) => ({ outcome, config }) as RunStep;

	it('says why a condition went the way it did', () => {
		const config = { field: 'meta.amount', operator: 'greater_than', value: 1000 };
		const decided = { result: 'decided', branch: 'true', reason: '…' } as const;
		expect(outcome(step({ ...decided, actual: '1500.50' }, config), names).text).toBe(
			'Ja: Betrag ist 1.500,50'
		);
		// The value is withheld from those who may not view the document.
		expect(outcome(step(decided, config), names).text).toBe('Ja');
	});

	it('explains failures as far as it can', () => {
		expect(reason('meta.amount is not there; check that with "exists"', names)).toMatch(/^Betrag /);
		expect(reason('POST /a on erp answered 404', names)).toContain('404');
		expect(reason('something new', names)).toBe('Der Server sagt: something new');
	});
});
