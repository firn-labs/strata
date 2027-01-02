import type { Known } from '#lib/flow.ts';
import type { Names } from '#lib/words.ts';

/** What the settings of every kind of step have in common. */
export interface SettingsProps<Config> {
	config: Config;
	known: Known & Names;
	/** Names of the values that calls keep. */
	kept: string[];
	change: (config: Config) => void;
}
