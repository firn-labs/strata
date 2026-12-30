import { error } from '@sveltejs/kit';
import { ApiError } from './api';

/** Wait for what a page needs; a refusal becomes the matching error page. */
export async function required<T>(request: Promise<T>): Promise<T> {
	try {
		return await request;
	} catch (cause) {
		if (cause instanceof ApiError) error(cause.status || 503, cause.message);
		throw cause;
	}
}
