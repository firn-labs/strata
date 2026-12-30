import type { DocumentType, SearchCriteria } from './api';

/**
 * A search as it stands in the address of the search page: `text`, `type`,
 * `status`, `folder`, `from`, `to`, `page`, and for the fields of the type
 * `f.<key>` or, for numbers and dates, `f.<key>.from` and `f.<key>.to`.
 */
export function toCriteria(params: URLSearchParams, types: DocumentType[]): SearchCriteria {
	const given = (name: string) => params.get(name)?.trim() || undefined;
	const type = types.find(({ name }) => name === given('type'));
	const parts: string[] = [];
	if (given('type')) parts.push(`type:${quoted(given('type')!)}`);
	if (given('status')) parts.push(`status:${quoted(given('status')!)}`);
	for (const { key } of type?.fields ?? []) {
		const [exactly, from, to] = ['', '.from', '.to'].map((end) => given(`f.${key}${end}`));
		if (exactly) parts.push(`meta.${key}:${quoted(exactly)}`);
		if (comparable(from)) parts.push(`meta.${key}:>=${from}`);
		if (comparable(to)) parts.push(`meta.${key}:<=${to}`);
	}
	return {
		text: given('text'),
		filter: parts.join(' AND ') || undefined,
		folder: given('folder'),
		created_after: startOfDay(given('from')),
		created_before: startOfDay(given('to'), 1)
	};
}

/** A number or a date, which the server compares and which need no quotes. */
function comparable(value = ''): boolean {
	return /^(-?\d+(\.\d+)?|\d{4}-\d\d-\d\d)$/.test(value);
}

function quoted(value: string): string {
	return `"${value.replace(/["\\]/g, '\\$&')}"`;
}

/** When a day begins for the person searching; `later` moves on by days. */
function startOfDay(day: string | undefined, later = 0): string | undefined {
	const [year, month, date] = (day ?? '').split('-').map(Number);
	const start = new Date(year, month - 1, date + later);
	if (Number.isNaN(start.getTime())) return undefined;
	// The end of a day is just before the next one begins.
	return new Date(start.getTime() - (later ? 1 : 0)).toISOString();
}

/** `snippet` cut into parts, telling which of them were searched for. */
export function highlight(snippet: string, text: string): { text: string; match: boolean }[] {
	const words = [...text.matchAll(/"([^"]*)"|[^\s"]+/g)]
		.map((match) => (match[1] ?? match[0]).trim())
		.filter(Boolean)
		.sort((a, b) => b.length - a.length)
		.map((word) => word.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace(/\s+/g, '\\s+'));
	if (!words.length) return [{ text: snippet, match: false }];
	return snippet
		.split(new RegExp(`(${words.join('|')})`, 'giu'))
		.map((part, i) => ({ text: part, match: i % 2 === 1 }))
		.filter(({ text }) => text);
}
