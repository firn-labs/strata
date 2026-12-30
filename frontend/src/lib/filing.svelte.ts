import { api, ApiError, fitsUploadLimit, upload, type Document } from './api';
import { contentTypeOf, titleFrom } from './files';

/** One file on its way into a folder. */
export class FilingItem {
	readonly file: File;
	title = $state('');
	/** Whether to file a document of its own although the title is taken. */
	separate = $state(false);
	/** Empty for a document without a type; `undefined` until somebody chose. */
	type = $state<string>();
	metadata = $state<Record<string, string>>({});
	state = $state<'ready' | 'sending' | 'failed' | 'done'>('ready');
	progress = $state(0);
	failure = $state<unknown>();
	/** Created by an attempt that failed later on; used again by the next. */
	created: string | undefined;

	constructor(file: File) {
		this.file = file;
		this.title = titleFrom(file.name);
	}

	/** The new document, with everything entered so far. */
	async #document(folder: string | null): Promise<string> {
		const details = {
			title: this.title.trim(),
			doc_type: this.type,
			metadata: Object.fromEntries(Object.entries(this.metadata).filter(([, value]) => value))
		};
		if (this.created) await api.updateDocument(this.created, details);
		else this.created = (await api.createDocument({ folder, ...details })).id;
		return this.created;
	}

	async send(folder: string | null, existing: Document | undefined, putInUse: boolean) {
		this.state = 'sending';
		this.progress = 0;
		this.failure = undefined;
		try {
			// Before there is a document without a file.
			if (!fitsUploadLimit(this.file)) throw new ApiError(413, '');
			const versionOf = this.separate ? undefined : existing?.id;
			const id = versionOf ?? (await this.#document(folder));
			await upload(id, this.file, contentTypeOf(this.file), '', (p) => (this.progress = p));
			if (!versionOf && putInUse) await api.changeStatus(id, 'in_use');
			this.state = 'done';
		} catch (error) {
			this.state = 'failed';
			this.failure = error;
		}
	}
}

/** Files that wait to be filed. They stay while the user looks around. */
class Filing {
	/** The folder they go to; `null` is "without folder". */
	folder = $state<string | null>(null);
	items = $state<FilingItem[]>([]);
	open = $state(false);
	skippedFolders = $state(false);

	sending = $state(false);

	start(folder: string | null, files: File[] = [], skippedFolders = false) {
		if (this.sending) return;
		if (folder !== this.folder) this.items = [];
		this.folder = folder;
		this.open = true;
		this.skippedFolders = skippedFolders;
		this.add(files);
	}

	add(files: File[]) {
		this.items.push(...files.map((file) => new FilingItem(file)));
	}

	/** Files everything that waits, one after the other. Returns how many worked. */
	async submit(existing: (item: FilingItem) => Document | undefined, putInUse: boolean) {
		this.sending = true;
		for (const item of this.items) await item.send(this.folder, existing(item), putInUse);
		this.sending = false;
		const failed = this.items.filter(({ state }) => state === 'failed');
		const done = this.items.length - failed.length;
		this.items = failed;
		this.open = failed.length > 0;
		return done;
	}

	close() {
		this.items = [];
		this.open = false;
	}
}

export const filing = new Filing();

export function carriesFiles(event: DragEvent): boolean {
	return event.dataTransfer?.types.includes('Files') ?? false;
}

/** The files dropped, and whether there were folders among them. */
export function droppedFiles(event: DragEvent): { files: File[]; folders: boolean } {
	const items = [...(event.dataTransfer?.items ?? [])].filter((item) => item.kind === 'file');
	const isFolder = (item: DataTransferItem) => item.webkitGetAsEntry()?.isDirectory ?? false;
	return {
		files: items
			.filter((item) => !isFolder(item))
			.map((item) => item.getAsFile())
			.filter((file) => file !== null),
		folders: items.some(isFolder)
	};
}

const DOCUMENT = 'application/x-strata-document';

export function dragDocument(event: DragEvent, document: { id: string; title: string }) {
	event.dataTransfer?.setData(DOCUMENT, JSON.stringify({ id: document.id, title: document.title }));
}

export function carriesDocument(event: DragEvent): boolean {
	return event.dataTransfer?.types.includes(DOCUMENT) ?? false;
}

export function droppedDocument(event: DragEvent): { id: string; title: string } {
	return JSON.parse(event.dataTransfer?.getData(DOCUMENT) || '{}');
}
