/** Typed access to the server's API; see docs/access-api.md and docs/content-api.md. */

export type Level = 'view' | 'edit' | 'manage';
export type Status = 'draft' | 'in_use' | 'archived' | 'deletable';
export type Classification = 'public' | 'internal' | 'confidential' | 'strictly_confidential';
export type Action =
	| 'view'
	| 'edit'
	| 'move'
	| 'delete'
	| 'change_status'
	| 'set_retention'
	| 'classify'
	| 'view_audit';

export interface Identity {
	user: string;
	display_name: string;
	groups: string[];
	administrator: boolean;
}

export type Trustee = 'anyone' | { user: string } | { group: string };
export type AccessList = Record<Level, Trustee[]>;

export interface Folder {
	id: string;
	path: string;
	/** `null`: listed only because something below it is accessible. */
	level: Level | null;
}

export interface FolderDetails {
	id: string;
	path: string;
	access: AccessList | null;
}

export interface Document {
	id: string;
	title: string;
	owner: string;
	doc_type: string | null;
	keywords: string[];
	metadata: Record<string, string>;
	folder: string | null;
	access: AccessList | null;
	status: Status;
	classification: Classification;
	version: number | null;
	content: { size: number; content_type: string } | null;
	retention: { delete_after: string } | null;
	created_at: string;
	updated_at: string;
}

export interface DocumentView extends Document {
	permitted: Action[];
	manageable: boolean;
}

export interface Version {
	version: number;
	size: number;
	content_type: string;
	comment: string | null;
	restored_from: number | null;
	created_by: string;
	created_at: string;
}

export interface Directory {
	users: { name: string; display_name: string }[];
	groups: string[];
}

export interface User {
	name: string;
	display_name: string;
	administrator: boolean;
	disabled: boolean;
	service: boolean;
	has_password: boolean;
	sso_subject: string | null;
	groups: string[];
}

export interface Group {
	name: string;
	members: { user: string; from_sso: boolean }[];
}

export class ApiError extends Error {
	/** 0 if the server could not be reached. */
	readonly status: number;

	constructor(status: number, message: string) {
		super(message);
		this.status = status;
	}
}

export type Fetch = typeof fetch;

/** Called when the server no longer knows who we are. */
let onSignedOut = () => {};
export function whenSignedOut(callback: () => void) {
	onSignedOut = callback;
}

function failure(status: number, body: string, path: string): ApiError {
	let message = '';
	try {
		message = JSON.parse(body).error ?? '';
	} catch {
		// A proxy answered in place of the server.
	}
	if (status === 401 && !path.startsWith('/auth/')) onSignedOut();
	return new ApiError(status, message);
}

async function request(
	method: string,
	path: string,
	{
		body,
		fetch: send = fetch,
		signal
	}: { body?: unknown; fetch?: Fetch; signal?: AbortSignal } = {}
): Promise<Response> {
	let response: Response;
	try {
		response = await send(`/api${path}`, {
			method,
			signal,
			headers: body === undefined ? undefined : { 'Content-Type': 'application/json' },
			body: body === undefined ? undefined : JSON.stringify(body)
		});
	} catch (error) {
		if (signal?.aborted) throw error;
		throw new ApiError(0, '');
	}
	if (!response.ok) throw failure(response.status, await response.text(), path);
	return response;
}

async function get<T>(path: string, fetch?: Fetch): Promise<T> {
	return (await request('GET', path, { fetch })).json();
}

async function send<T>(method: string, path: string, body?: unknown): Promise<T> {
	const response = await request(method, path, { body });
	return response.status === 204 ? (undefined as T) : response.json();
}

const part = encodeURIComponent;

export const api = {
	signInOptions: (fetch?: Fetch) =>
		get<{ setup_required: boolean; sso: boolean; max_upload_bytes: number }>(
			'/auth/options',
			fetch
		),
	me: (fetch?: Fetch) => get<Identity>('/auth/me', fetch),
	setup: (body: { code: string; name: string; display_name?: string; password: string }) =>
		send<Identity>('POST', '/setup', body),
	signIn: (name: string, password: string) =>
		send<Identity>('POST', '/auth/login', { name, password }),
	signOut: () => send<void>('POST', '/auth/logout'),
	changePassword: (current: string, next: string) =>
		send<void>('POST', '/auth/password', { current, new: next }),

	directory: (fetch?: Fetch) => get<Directory>('/directory', fetch),
	users: (fetch?: Fetch) => get<User[]>('/users', fetch),
	createUser: (body: {
		name: string;
		display_name?: string;
		password?: string;
		administrator: boolean;
		sso_subject?: string;
	}) => send<User>('POST', '/users', body),
	updateUser: (
		name: string,
		body: {
			display_name?: string;
			password?: string;
			administrator?: boolean;
			disabled?: boolean;
			sso_subject?: string;
		}
	) => send<User>('PATCH', `/users/${part(name)}`, body),
	groups: (fetch?: Fetch) => get<Group[]>('/groups', fetch),
	createGroup: (name: string) => send<Group>('POST', '/groups', { name }),
	deleteGroup: (name: string) => send<void>('DELETE', `/groups/${part(name)}`),
	setMember: (group: string, user: string, member: boolean) =>
		send<void>(member ? 'PUT' : 'DELETE', `/groups/${part(group)}/members/${part(user)}`),

	folders: (fetch?: Fetch) => get<Folder[]>('/folders', fetch),
	folder: (id: string, fetch?: Fetch) => get<FolderDetails>(`/folders/${id}`, fetch),
	createFolder: (path: string) => send<FolderDetails>('POST', '/folders', { path }),
	moveFolder: (id: string, path: string) =>
		send<FolderDetails>('PATCH', `/folders/${id}`, { path }),
	deleteFolder: (id: string) => send<void>('DELETE', `/folders/${id}`),
	setFolderAccess: (id: string, access: AccessList | null) =>
		send<FolderDetails>('PUT', `/folders/${id}/access`, access),

	/** The documents filed directly in `folder`, or those outside any folder. */
	documents: (folder: string | null, fetch?: Fetch) =>
		get<Document[]>(
			folder === null ? '/documents?unfiled=true' : `/documents?folder=${part(folder)}`,
			fetch
		),
	document: (id: string, fetch?: Fetch) => get<DocumentView>(`/documents/${id}`, fetch),
	createDocument: (title: string, folder: string | null) =>
		send<Document>('POST', '/documents', { title, folder }),
	updateDocument: (
		id: string,
		body: Partial<Pick<Document, 'title' | 'keywords' | 'metadata'>> & {
			/** Empty clears it. */
			doc_type?: string;
			folder?: string;
		}
	) => send<Document>('PATCH', `/documents/${id}`, body),
	deleteDocument: (id: string) => send<unknown>('DELETE', `/documents/${id}`),
	changeStatus: (id: string, to: Status, comment?: string) =>
		send<Document>('POST', `/documents/${id}/status`, { to, comment: comment || undefined }),
	classify: (id: string, to: Classification) =>
		send<Document>('PUT', `/documents/${id}/classification`, { to }),
	setDocumentAccess: (id: string, access: AccessList | null) =>
		send<AccessList | null>('PUT', `/documents/${id}/access`, access),
	versions: (id: string, fetch?: Fetch) => get<Version[]>(`/documents/${id}/versions`, fetch),
	restore: (id: string, version: number) =>
		send<Document>('POST', `/documents/${id}/versions/${version}/restore`, {}),
	content: (id: string, version: number, signal?: AbortSignal) =>
		request('GET', `/documents/${id}/versions/${version}/content`, { signal })
};

export function contentUrl(id: string, version: number): string {
	return `/api/documents/${id}/versions/${version}/content`;
}

/**
 * The server refuses larger files. Better to know before sending: browsers
 * often miss an answer that comes while they are still at it.
 */
let uploadLimit = Infinity;
export function setUploadLimit(bytes: number) {
	uploadLimit = bytes;
}

export function fitsUploadLimit(file: File): boolean {
	return file.size <= uploadLimit;
}

/** Upload a file as the document's next version. `fetch` cannot report progress. */
export function upload(
	id: string,
	file: File,
	contentType: string,
	comment = '',
	onProgress: (fraction: number) => void = () => {}
): Promise<Document> {
	if (!fitsUploadLimit(file)) return Promise.reject(new ApiError(413, ''));
	const path = `/documents/${id}/content${comment ? `?comment=${part(comment)}` : ''}`;
	return new Promise((resolve, reject) => {
		const xhr = new XMLHttpRequest();
		xhr.open('PUT', `/api${path}`);
		xhr.setRequestHeader('Content-Type', contentType);
		xhr.upload.onprogress = (event) => {
			if (event.lengthComputable) onProgress(event.loaded / event.total);
		};
		xhr.onload = () => {
			if (xhr.status >= 200 && xhr.status < 300) resolve(JSON.parse(xhr.responseText));
			else reject(failure(xhr.status, xhr.responseText, path));
		};
		xhr.onerror = () => reject(new ApiError(0, ''));
		xhr.send(file);
	});
}
