/** Heights in pixels: enough for three lines of text, and for differences to show. */
const THINNEST = 72;
const THICKEST = 152;

/**
 * How thick each version is drawn, in the order given (oldest first): the
 * longer it was in force, the thicker. The newest one lasts until `now`.
 */
export function layerHeights(created: string[], now: Date): number[] {
	const starts = created.map((time) => new Date(time).getTime());
	const ends = [...starts.slice(1), now.getTime()];
	const lasted = starts.map((start, i) => Math.max(0, ends[i] - start));
	const longest = Math.max(...lasted, 1);
	return lasted.map((time) => Math.round(THINNEST + (THICKEST - THINNEST) * (time / longest)));
}
