import { ApiError, type FieldKind } from '#lib/api.ts';
import { de } from './de';
import { en, type Messages } from './en';

const LOCALES = { en, de };
export type Locale = keyof typeof LOCALES;

const STORED = 'strata.locale';

/** What was chosen before, else the first language of the browser we speak. */
export function pickLocale(stored: string | null, preferred: readonly string[]): Locale {
	const known = (tag: string | null): tag is Locale => tag !== null && Object.hasOwn(LOCALES, tag);
	if (known(stored)) return stored;
	return preferred.map((tag) => tag.toLowerCase().split('-')[0]).find(known) ?? 'en';
}

class I18n {
	locale = $state<Locale>('en');

	get t(): Messages {
		return LOCALES[this.locale];
	}

	get choices(): { locale: Locale; name: string }[] {
		return Object.entries(LOCALES).map(([locale, { language }]) => ({
			locale: locale as Locale,
			name: language
		}));
	}

	start() {
		this.locale = pickLocale(localStorage.getItem(STORED), navigator.languages);
	}

	choose(locale: Locale) {
		this.locale = locale;
		localStorage.setItem(STORED, locale);
	}

	date(time: string): string {
		return new Intl.DateTimeFormat(this.locale, { dateStyle: 'medium' }).format(new Date(time));
	}

	/** Day and time. */
	moment(time: string): string {
		return new Intl.DateTimeFormat(this.locale, { dateStyle: 'medium', timeStyle: 'short' }).format(
			new Date(time)
		);
	}

	/** A field's value as people here write it. */
	value(kind: FieldKind | undefined, value: string): string {
		if (kind === 'boolean') return this.t.types.yesNo(value);
		// Midnight here, or the day could turn into the one before.
		if (kind === 'date' && /^\d{4}-\d\d-\d\d$/.test(value)) return this.date(`${value}T00:00`);
		if (kind === 'number' && /^-?\d+(\.\d+)?$/.test(value)) {
			// As text, because numbers would round long ones.
			const minimumFractionDigits = Math.min(value.split('.')[1]?.length ?? 0, 20);
			return new Intl.NumberFormat(this.locale, {
				minimumFractionDigits,
				maximumFractionDigits: 20
			}).format(value as Intl.StringNumericLiteral);
		}
		return value;
	}

	/** What to tell the user; `known` explains statuses that mean something specific here. */
	error(error: unknown, known: Partial<Record<number, string>> = {}): string {
		const { errors } = this.t;
		if (!(error instanceof ApiError)) {
			console.error(error);
			return errors.server;
		}
		const general: Partial<Record<number, string>> = {
			0: errors.offline,
			403: errors.forbidden,
			404: errors.notFound,
			409: errors.conflict,
			413: errors.tooLarge
		};
		const text = known[error.status] ?? general[error.status];
		if (text) return text;
		if (error.status >= 500 || !error.message) return errors.server;
		return `${errors.invalid} ${errors.details(error.message)}`;
	}
}

export const i18n = new I18n();
