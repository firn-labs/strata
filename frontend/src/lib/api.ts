/** Typed access to the server's API; see the pages in docs/. For flows, see workflow.ts. */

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
	/** The types of documents it takes; empty if it takes anything. */
	doc_types: string[];
}

export interface FolderDetails {
	id: string;
	path: string;
	access: AccessList | null;
	/** `null`: as in the folder above; empty: anything. */
	doc_types: string[] | null;
}

export type FieldKind = 'text' | 'number' | 'date' | 'boolean' | 'choice';

export interface Field {
	/** Key in the document's metadata. */
	key: string;
	label: string;
	kind: FieldKind;
	required: boolean;
	options?: string[];
}

export interface DocumentType {
	name: string;
	fields: Field[];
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
	/** What became of reading the file's text; `null` without a file. */
	text: 'pending' | 'stored' | 'empty' | 'unsupported' | 'failed' | null;
	permitted: Action[];
	manageable: boolean;
}

export interface SearchHit {
	id: string;
	title: string;
	folder: string | null;
	doc_type: string | null;
	status: Status;
	content_type: string | null;
	updated_at: string;
	created_at: string;
	/** Where the text mentions what was looked for. */
	snippet: string | null;
}

export interface SearchCriteria {
	text?: string;
	/** See docs/search-api.md. */
	filter?: string;
	folder?: string;
	created_after?: string;
	created_before?: string;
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
	email: string | null;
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

/** Something a flow can talk to. */
export interface Connection {
	name: string;
	url: string;
	/** The rest is for administrators only. */
	private_network?: boolean;
	access?: Trustee[];
	/** The names of the headers that are kept secret. */
	secrets?: string[];
}

/** How the installation is doing. */
export interface Operations {
	version: string;
	database: { version: string; bytes: number };
	storage: {
		name: string;
		files: number;
		bytes: number;
		free: number | null;
		available: boolean;
	}[];
	documents: number;
	backups: {
		directory: string;
		schedule: { at: string; time_zone: string; keep: number } | null;
		count: number;
		last: {
			name: string;
			created_at: string;
			scheduled: boolean;
			documents: number;
			bytes: number;
			problems: number;
		} | null;
		failure: { at: string; reason: string } | null;
		unreadable: boolean;
	} | null;
	texts: {
		waiting: number;
		failed: number;
		empty: number;
		unsupported: number;
		recognition: boolean;
	};
	mails: { configured: boolean; waiting: number; failed: number };
	retention: { expired: number };
}

/** Documents that cannot be found by what they say. */
export interface Textless {
	documents: { id: string; title: string; text: 'failed' | 'empty' | 'unsupported' }[];
	/** How many there are besides. */
	others: number;
}

export interface Notification {
	id: number;
	kind: 'message' | 'task' | 'task_overdue' | 'task_escalated' | 'retention';
	subject: string;
	text: string;
	task: string | null;
	created_at: string;
	read: boolean;
	/** `null` also if we may not view it. */
	document: { id: string; title: string } | null;
}

export class ApiError extends Error {
	/** 0 if the server could not be reached. */
	readonly status: number;
	/** The rules of a type or folder do not allow this. */
	readonly unfit: boolean;
	/** Everything that is wrong with a flow. */
	readonly problems: string[];

	constructor(status: number, message: string, unfit = false, problems: string[] = []) {
		super(message);
		this.status = status;
		this.unfit = unfit;
		this.problems = problems;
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
	let unfit = false;
	let problems: string[] = [];
	try {
		const answer = JSON.parse(body);
		message = answer.error ?? '';
		unfit = 'fields' in answer || 'doc_types' in answer;
		problems = answer.problems ?? [];
	} catch {
		// A proxy answered in place of the server.
	}
	if (status === 401 && !path.startsWith('/auth/')) onSignedOut();
	return new ApiError(status, message, unfit, problems);
}

async function request(
	method: string,
	path: string,
	{
		body,
		fetch: send = fetch,
		signal,
		base = '/api'
	}: { body?: unknown; fetch?: Fetch; signal?: AbortSignal; base?: string } = {}
): Promise<Response> {
	let response: Response;
	try {
		response = await send(`${base}${path}`, {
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

/** Requests for JSON to the service below `base`. */
export function connect(base: string) {
	return {
		async get<T>(path: string, fetch?: Fetch): Promise<T> {
			return (await request('GET', path, { fetch, base })).json();
		},
		async send<T>(method: string, path: string, body?: unknown): Promise<T> {
			const response = await request(method, path, { body, base });
			return response.status === 204 ? (undefined as T) : response.json();
		}
	};
}

const { get, send } = connect('/api');

const part = encodeURIComponent;

export function query(values: object): string {
	return new URLSearchParams(
		Object.entries(values)
			.filter(([, value]) => value !== undefined && value !== '')
			.map(([key, value]) => [key, String(value)])
	).toString();
}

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
		email?: string;
	}) => send<User>('POST', '/users', body),
	updateUser: (
		name: string,
		body: {
			display_name?: string;
			password?: string;
			administrator?: boolean;
			disabled?: boolean;
			sso_subject?: string;
			/** Empty removes it. */
			email?: string;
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

	/** `null`: as in the folder above; empty: anything. */
	setFolderTypes: (id: string, types: string[] | null) =>
		send<FolderDetails>('PUT', `/folders/${id}/doc-types`, types),

	types: (fetch?: Fetch) => get<DocumentType[]>('/document-types', fetch),
	createType: (type: DocumentType) => send<DocumentType>('POST', '/document-types', type),
	updateType: (name: string, type: DocumentType) =>
		send<DocumentType>('PUT', `/document-types/${part(name)}`, type),
	deleteType: (name: string) => send<void>('DELETE', `/document-types/${part(name)}`),

	connections: (fetch?: Fetch) => get<Connection[]>('/connections', fetch),
	/** Secrets that are not mentioned stay, `null` removes one. */
	setConnection: (
		name: string,
		body: {
			url: string;
			private_network: boolean;
			access: Trustee[];
			secrets: Record<string, string | null>;
		}
	) => send<Connection>('PUT', `/connections/${part(name)}`, body),
	deleteConnection: (name: string) => send<void>('DELETE', `/connections/${part(name)}`),

	operations: (fetch?: Fetch) => get<Operations>('/operations', fetch),
	textless: (fetch?: Fetch) => get<Textless>('/operations/texts', fetch),
	retryTexts: () => send<{ retried: number }>('POST', '/operations/texts/retry'),
	retryMails: () => send<{ retried: number }>('POST', '/operations/mails/retry'),

	/** Newest first; `before` is the last one of the page before. */
	notifications: (page: { limit: number; before?: number }, fetch?: Fetch) =>
		get<{ unread: number; notifications: Notification[] }>(`/notifications?${query(page)}`, fetch),
	markRead: (which: { id: number } | { up_to: number }) =>
		send<void>('POST', '/notifications/read', which),

	search: (criteria: SearchCriteria & { limit: number; offset: number }, fetch?: Fetch) =>
		get<{ total: number; hits: SearchHit[] }>(`/search?${query(criteria)}`, fetch),
	years: (criteria: SearchCriteria, fetch?: Fetch) =>
		get<{ period: string; count: number }[]>(
			`/search/timeline?${query({ ...criteria, granularity: 'year' })}`,
			fetch
		),

	/** The documents filed directly in `folder`, or those outside any folder. */
	documents: (folder: string | null, fetch?: Fetch) =>
		get<Document[]>(
			folder === null ? '/documents?unfiled=true' : `/documents?folder=${part(folder)}`,
			fetch
		),
	document: (id: string, fetch?: Fetch) => get<DocumentView>(`/documents/${id}`, fetch),
	createDocument: (body: {
		title: string;
		folder: string | null;
		doc_type?: string;
		metadata?: Record<string, string>;
	}) => send<Document>('POST', '/documents', body),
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

/** A ZIP file with what we may view in the folder and below. */
export function folderExportUrl(id: string): string {
	return `/api/folders/${id}/export`;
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
