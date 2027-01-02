/** What the guided first setup offers after the first account exists. */

import type { DocumentType, FieldKind } from './api';
import type { Messages } from './i18n/en';
import { keyFrom, plain } from './types';

export const GUIDE_STEPS = ['people', 'folder', 'types', 'done'] as const;
export type GuideStep = (typeof GUIDE_STEPS)[number];

export const isGuideStep = (name: string): name is GuideStep =>
	GUIDE_STEPS.some((step) => step === name);

/** `Jörg Müller` → `joerg.mueller` */
export const userNameFrom = (displayName: string): string => plain(displayName, '.').slice(0, 64);

/** The details each type starts with, by their labels in the texts. Only the first is required. */
const TYPES = {
	invoice: { supplier: 'text', number: 'text', date: 'date', amount: 'number', due: 'date' },
	contract: { partner: 'text', start: 'date', end: 'date', notice: 'text' },
	letter: { sender: 'text', date: 'date', reference: 'text' }
} satisfies Record<string, Record<string, FieldKind>>;
export type TypeTemplate = keyof typeof TYPES;
export const TYPE_TEMPLATES = Object.keys(TYPES) as TypeTemplate[];

/** A document type in the words of the language somebody sets Strata up in. */
export function typeFrom(template: TypeTemplate, t: Messages['setup']['templates']): DocumentType {
	const { name, fields } = t[template];
	const labels: Record<string, string> = fields;
	const taken: string[] = [];
	return {
		name,
		fields: Object.entries(TYPES[template]).map(([field, kind], i) => {
			const key = keyFrom(labels[field], taken);
			taken.push(key);
			return { key, label: labels[field], kind, required: i === 0 };
		})
	};
}
