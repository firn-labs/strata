import type { Operations } from '#lib/api.ts';

/** What somebody should look after, the most urgent first. */
export type Concern =
	| 'storageUnavailable'
	| 'backupsUnreadable'
	| 'backupFailed'
	| 'noBackup'
	| 'backupOld'
	| 'backupIncomplete'
	| 'storageFull'
	| 'engineMissing'
	| 'versionsDiffer'
	| 'textsFailed'
	| 'mailsFailed'
	| 'retentionExpired';

const DAY = 24 * 60 * 60 * 1000;
const LITTLE_SPACE = 5e9;

export function concerns(state: Operations, engine: string | null, now = Date.now()): Concern[] {
	const { backups, storage, texts, mails, retention } = state;
	const last = backups?.last;
	// The schedule makes one every day; by hand, people do it less often.
	const limit = (backups?.schedule ? 2 : 8) * DAY;
	const found: [Concern, boolean][] = [
		['storageUnavailable', storage.some(({ available }) => !available)],
		['backupsUnreadable', !!backups?.unreadable],
		['backupFailed', !!backups?.failure],
		['noBackup', !last && !backups?.unreadable && !backups?.failure],
		['backupOld', !!last && !backups?.failure && now - Date.parse(last.created_at) > limit],
		['backupIncomplete', !!last?.problems],
		['storageFull', storage.some(({ free }) => free !== null && free < LITTLE_SPACE)],
		['engineMissing', engine === null],
		['versionsDiffer', engine !== null && engine !== state.version],
		['textsFailed', texts.failed > 0],
		['mailsFailed', mails.failed > 0],
		['retentionExpired', retention.expired > 0]
	];
	return found.filter(([, applies]) => applies).map(([concern]) => concern);
}
