/** Flows and what they did, in plain words. */

import type { DocumentType, FieldKind, Status, Trustee } from './api';
import type { Problem } from './flow';
import { folderName } from './folders';
import { i18n } from './i18n/index.svelte';
import type { ConditionConfig, FlowNode, Run, RunStep, Somebody } from './workflow';

/** What names mean here: accounts and the fields of document types. */
export interface Names {
	nameOf: (user: string) => string;
	types: DocumentType[];
}

export const whoName = (who: Somebody, { nameOf }: Names): string =>
	'user' in who ? nameOf(who.user) : who.group;

export const people = (who: Trustee[], names: Names): string =>
	who.map((one) => (one === 'anyone' ? i18n.t.access.anyone : whoName(one, names))).join(', ');

/** What a field of a document holds. `meta.` marks details. */
export function kindOf(field: string, types: DocumentType[]): FieldKind | undefined {
	return types
		.flatMap(({ fields }) => fields)
		.find(({ key }) => `meta.${key}` === field && field.startsWith('meta.'))?.kind;
}

export function fieldName(field: string, types: DocumentType[]): string {
	const t = i18n.t.flows;
	if (field.startsWith('input.')) return t.keptValue(field.slice(6));
	if (Object.hasOwn(t.fields, field)) return t.fields[field as keyof typeof t.fields];
	const key = field.replace(/^meta\./, '');
	return types.flatMap(({ fields }) => fields).find((known) => known.key === key)?.label ?? key;
}

/** `/a/b` → `a / b` */
const place = (path: string) => path.slice(1).replaceAll('/', ' / ');

function valueOf(field: string, value: unknown, names: Names): string {
	const text = typeof value === 'object' ? JSON.stringify(value) : String(value);
	if (field === 'status' && Object.hasOwn(i18n.t.status, text))
		return i18n.t.status[text as Status];
	if (field === 'owner') return names.nameOf(text);
	if (field === 'folder') return place(text);
	const dated = /^\d{4}-\d\d-\d\d$/.test(text);
	const kind = typeof value === 'number' ? 'number' : dated ? 'date' : undefined;
	return i18n.value(kindOf(field, names.types) ?? kind, text);
}

/** `{{meta.amount}}` → `[Amount]` */
function withNames(text: string, { types }: Names): string {
	return text.replace(/\{\{(.*?)\}\}/gs, (_, name) => `[${fieldName(name.trim(), types)}]`);
}

const field = (config: ConditionConfig) => config.field ?? `input.${config.input}`;

/** What a node does: a heading, and the settings that matter. */
export function describe({ config }: Pick<FlowNode, 'config'>, names: Names) {
	const t = i18n.t.flows;
	const { words, kinds } = t;
	const list = (parts: (string | false | undefined)[]) => parts.filter(Boolean).join(' · ');
	if ('source' in config) {
		const title = t.trigger[config.source];
		if (config.source === 'manual') return { title, text: '' };
		if (config.source === 'schedule') {
			const { weekdays = [], month_days = [] } = config;
			const days = weekdays.length
				? words.and(weekdays.map((day) => t.weekdays[day]))
				: month_days.length
					? words.monthDays(month_days)
					: t.trigger.daily;
			const folder = config.folder && words.each(place(config.folder));
			return { title, text: list([words.at(days, config.at), folder, config.filter]) };
		}
		const folder = config.folder
			? words.in(place(config.folder))
			: !config.doc_type && words.anywhere;
		const changed = config.source === 'status_changed' && [
			config.from && words.was(i18n.t.status[config.from]),
			config.to && words.become(i18n.t.status[config.to])
		];
		return { title, text: list([...(changed || []), config.doc_type, folder]) };
	}
	if ('action' in config) {
		const title = kinds[config.action].name;
		switch (config.action) {
			case 'move':
				return { title, text: config.folder ? words.into(place(config.folder)) : words.open };
			case 'set_metadata': {
				const values = Object.entries(config.values)
					.filter(([key]) => key)
					.map(([key, value]) => {
						const text = value?.includes('{{')
							? withNames(value, names)
							: value && valueOf(`meta.${key}`, value, names);
						return `${fieldName(`meta.${key}`, names.types)}: ${text || words.cleared}`;
					});
				return { title, text: values.join(', ') || words.open };
			}
			case 'change_status':
				return { title, text: words.become(i18n.t.status[config.to]) };
			case 'notify':
				return {
					title,
					text: words.and(config.to.map((who) => whoName(who, names))) || words.open
				};
			case 'call':
				return { title, text: config.connection || words.open };
		}
	}
	if ('operator' in config) {
		const title = kinds.condition.name;
		if (!(config.field || config.input)) return { title, text: words.open };
		const name = field(config);
		const dated = /^\d{4}-\d\d-\d\d$/.test(String(config.value));
		const operator = (dated ? t.condition.dates : t.condition.operators)[config.operator];
		const value = config.operator === 'exists' ? '' : valueOf(name, config.value ?? '', names);
		return { title, text: `${fieldName(name, names.types)} ${operator} ${value}`.trim() + '?' };
	}
	const people = words.or(config.assignees.map((who) => whoName(who, names)));
	const due = config.due_days ? words.within(config.due_days) : undefined;
	return {
		title: kinds.approval.name,
		text: people ? list([words.by(people), due]) : words.open
	};
}

/** What came of a step: what happened, and more about it if there is more. */
export function outcome(step: RunStep, names: Names): { text: string; more?: string } {
	const { did } = i18n.t.runs;
	const { outcome } = step;
	switch (outcome.result) {
		case 'triggered':
			return { text: did.triggered };
		case 'executed': {
			const status = /^[A-Z]+ .* answered (\d+)/s.exec(outcome.detail ?? '')?.[1];
			if (status) return { text: did.answered(status) };
			return { text: /^already\b/.test(outcome.detail ?? '') ? did.already : did.executed };
		}
		case 'decided': {
			const answer = i18n.t.flows.exit[outcome.branch];
			const config = step.config as ConditionConfig;
			const name = fieldName(field(config), names.types);
			if (outcome.actual !== undefined && outcome.actual !== null) {
				const value = valueOf(field(config), outcome.actual, names);
				return { text: did.decided(answer, name, value) };
			}
			const missing = config.operator === 'exists' && / is not there$/.test(outcome.reason);
			return { text: missing ? did.decidedMissing(answer, name) : answer };
		}
		case 'answered':
			return { text: did[outcome.branch](names.nameOf(outcome.by)), more: outcome.comment };
		case 'failed':
			return { text: did.failed, more: reason(outcome.error, names) };
	}
}

/** Why something did not work. What we have no words for stays as it is. */
export function reason(error: string, { types }: Names): string {
	const t = i18n.t.runs.reasons;
	const missing = /^((?:meta|input)\.\S+|title|owner|doc_type|team|folder|status) is not there/;
	const field = missing.exec(error)?.[1];
	if (field) return t.missing(fieldName(field, types));
	const odd = /^(\S+) is .*, which cannot be compared with /s.exec(error)?.[1];
	if (odd) return t.compare(fieldName(odd, types));
	const status = /^(?:GET|POST|PUT|PATCH|DELETE) .* answered (\d+)/s.exec(error)?.[1];
	if (status) return t.other(status);
	for (const [pattern, text] of [
		[/^this run is not about a document/, t.noDocument],
		[/^the document is gone, or/, t.gone],
		[/has no active account/, t.person],
		[/^nobody is responsible/, t.nobody],
		[/^the server cannot be reached/, t.unreachable],
		[/^the connection '.*' does not work/s, t.connection],
		[/^the document lacks information/, t.details],
		[/^this folder only takes/, t.types]
	] as const) {
		if (pattern.test(error)) return text;
	}
	return t.server(error);
}

export const isOver = ({ status }: Pick<Run, 'status'>) =>
	status !== 'running' && status !== 'waiting';

export const shortPlace = (path: string | null) => (path ? folderName(path) : i18n.t.nav.unfiled);

export const problemText = ({ code, text = '' }: Problem): string =>
	code === 'server' ? i18n.t.runs.reasons.server(text) : i18n.t.flows.problem[code];
