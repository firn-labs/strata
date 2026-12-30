import type { DocumentType, Field } from './api';

/** `Fällig am` → `faellig_am`: a key for a new field, unlike those in `taken`. */
export function keyFrom(label: string, taken: string[]): string {
	const spelled: Record<string, string> = { ä: 'ae', ö: 'oe', ü: 'ue', ß: 'ss' };
	const key =
		label
			.normalize('NFC')
			.toLowerCase()
			.replace(/[äöüß]/g, (letter) => spelled[letter])
			.normalize('NFD')
			.replace(/\p{M}/gu, '')
			.replace(/[^a-z0-9]+/g, '_')
			.replace(/^_+|_+$/g, '')
			.slice(0, 40) || 'field';
	for (let n = 1; ; n++) {
		const candidate = n === 1 ? key : `${key}_${n}`;
		if (!taken.includes(candidate)) return candidate;
	}
}

/** The types a folder takes; `accepted` comes from the server. */
export function typesFor(types: DocumentType[], accepted: string[]): DocumentType[] {
	return accepted.length ? types.filter(({ name }) => accepted.includes(name)) : types;
}

export function missingFields(
	type: DocumentType | undefined,
	metadata: Record<string, string>
): Field[] {
	return (type?.fields ?? []).filter(({ key, required }) => required && !metadata[key]?.trim());
}
