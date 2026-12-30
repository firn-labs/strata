import type { Classification, Level, Status } from '#lib/api.ts';

const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

const status: Record<Status, string> = {
	draft: 'Draft',
	in_use: 'In use',
	archived: 'Archived',
	deletable: 'Released for deletion'
};
const classification: Record<Classification, string> = {
	public: 'Public',
	internal: 'Internal',
	confidential: 'Confidential',
	strictly_confidential: 'Strictly confidential'
};
const level: Record<Level, string> = { view: 'View', edit: 'Edit', manage: 'Manage' };

export const en = {
	language: 'English',
	cancel: 'Cancel',
	save: 'Save',
	close: 'Close',
	edit: 'Edit',
	remove: 'Remove',
	more: 'More',
	loading: 'Loading…',
	optional: 'optional',
	status,
	classification,
	level,

	errors: {
		offline: 'The server cannot be reached. Check your connection and try again.',
		forbidden: 'You are not allowed to do this.',
		notFound: 'This does not exist, or you have no access to it.',
		conflict: 'This does not fit the current state. Reload the page and try again.',
		tooLarge: 'The file is larger than this installation accepts.',
		invalid: 'The server did not accept this input.',
		server: 'The server could not complete this. Its log says why.',
		details: (text: string) => `Server: ${text}`,
		pageNotFound: 'Page not found',
		toStart: 'Go to the start page'
	},

	signIn: {
		title: 'Sign in',
		name: 'User name',
		password: 'Password',
		submit: 'Sign in',
		sso: 'Sign in with your organization',
		forgotten: 'Forgot your password? Whoever administers Strata can give you a new one.',
		wrong: 'User name or password is wrong.',
		blocked: 'Too many failed attempts. Try again in a minute.',
		ssoFailed:
			'Signing in through your organization did not work. Try again, or ask whoever administers Strata.',
		signOut: 'Sign out'
	},

	setup: {
		title: 'Set up Strata',
		intro: 'Create the first account. It administers users, groups, and folders.',
		code: 'Setup code',
		codeHint: 'The server writes it to its log, in the line “Setup code”.',
		name: 'User name',
		nameHint: 'Lower-case letters, digits, and . _ - @. It cannot be changed later.',
		displayName: 'Your name',
		password: 'Password',
		passwordHint: 'At least 12 characters',
		submit: 'Create account',
		wrongCode: 'This setup code is wrong. The server writes a new one at every start.',
		alreadyDone: 'Strata is already set up. Sign in instead.'
	},

	nav: {
		folders: 'Folders',
		open: 'Show folders',
		close: 'Hide folders',
		unfiled: 'Without folder',
		types: 'Document types',
		search: 'Search',
		users: 'Users and groups',
		account: 'Your account',
		expand: (name: string) => `Show folders in ${name}`,
		collapse: (name: string) => `Hide folders in ${name}`,
		skip: 'Skip to content'
	},

	start: {
		title: 'No folders yet',
		admin:
			'Documents are filed in folders, and folders decide who sees them. Create the first one.',
		member: 'Nobody has given you access to a folder yet. You can keep documents without a folder.'
	},

	folder: {
		create: 'New folder',
		createTitle: 'New folder',
		name: 'Name',
		nameInvalid: 'A name must not be empty or contain “/”.',
		location: 'Inside',
		topLevel: 'Top level',
		closed: 'A new folder at the top level is closed to everybody else until you give them access.',
		change: 'Rename or move',
		remove: 'Delete folder',
		removeText: (name: string) => `Delete the folder “${name}”? This works only while it is empty.`,
		notEmpty: 'The folder still contains something, perhaps documents you cannot see.',
		exists: 'There already is a folder of this name here.',
		access: 'Access',
		subfolders: 'Folders in here',
		types: 'Set document types',
		typesTitle: (name: string) => `What belongs in ${name}?`,
		typesQuestion: 'This folder takes',
		typesInherit: (name: string) => `the same as ${name}`,
		typesAny: 'any document',
		typesOnly: 'only these types',
		typesHint:
			'Also applies to folders inside that set nothing of their own, and only to what is filed or changed from now on.',
		takes: (types: string) => `Only takes: ${types}`,
		noAccess: 'You only see this folder because you have access to one inside it.'
	},

	documents: {
		title: 'Title contains',
		status: 'Status',
		allStatuses: 'All',
		preview: 'Preview',
		column: { title: 'Document', status: 'Status', owner: 'Owner', updated: 'Changed' },
		versions: (n: number) => count(n, 'version', 'versions'),
		noContent: 'No file yet',
		open: 'Open',
		empty: 'Nothing filed here yet',
		emptyFiling: 'Drag files here, or choose them.',
		emptyReading: 'You can read in this folder, but not file anything.',
		noMatch: 'No document matches the filter.',
		clearFilter: 'Clear filter',
		unfiledIntro: 'Only you see documents without a folder. Move them to a folder to share them.',
		moved: (title: string, folder: string) => `Moved “${title}” to ${folder}.`,
		selectHint: 'Select a document to see it here.'
	},

	filing: {
		action: 'File documents',
		title: (folder: string) => `File in ${folder}`,
		drop: (folder: string) => `Drop to file in ${folder}`,
		more: 'Drag more files here, or',
		choose: 'choose files',
		documentTitle: 'Title',
		ready: 'Ready to file',
		exists: 'This title already exists here.',
		asVersion: (n: number) => `File as version ${n}`,
		asNew: 'File as a new document',
		sending: 'Sending',
		failed: 'Not filed.',
		filed: 'Filed',
		initialStatus: 'Status of new documents',
		draftHint: 'Draft, visible only to me',
		noType: 'No type',
		chooseType: 'Please choose',
		submit: (n: number) => `File ${count(n, 'file', 'files')}`,
		retry: 'Try again',
		done: (n: number) => `${count(n, 'file', 'files')} filed.`,
		noFolders: 'Whole folders cannot be filed, only files.',
		leave: 'Files are still being sent. Leave anyway?'
	},

	preview: {
		label: 'Preview',
		none: 'This format cannot be shown here. Download the file to open it.',
		empty: 'This document has no file yet.',
		tooLarge: (size: string) => `The file is large (${size}).`,
		showAnyway: 'Show anyway',
		failed: 'The preview could not be loaded.',
		locked: 'This PDF is protected by a password. Download it to open it.',
		previous: 'Previous page',
		next: 'Next page',
		page: (n: number, of: number) => `Page ${n} of ${of}`,
		cut: 'Only the beginning is shown. Download the file for the rest.'
	},

	document: {
		back: (folder: string) => `Back to ${folder}`,
		download: 'Download',
		newVersion: 'New version',
		newVersionTitle: 'File a new version',
		file: 'File',
		comment: 'What changed?',
		fileVersion: 'File version',
		versions: 'Versions',
		thickness: 'The longer a version was in force, the thicker its layer.',
		version: (n: number) => `Version ${n}`,
		current: 'current',
		restoredFrom: (n: number) => `Restored from version ${n}`,
		firstVersion: 'First version',
		viewing: (n: number, of: number) => `You are viewing version ${n} of ${of}.`,
		showCurrent: 'Show current version',
		restore: 'Restore this version',
		restoreText: (n: number) => `Version ${n} is filed again as the newest one. Nothing is lost.`,
		details: 'Details',
		editTitle: 'Edit details',
		titleField: 'Title',
		statusField: 'Status',
		owner: 'Owner',
		type: 'Type',
		typeHint: (types: string) => `The folder only takes: ${types}`,
		missing: 'missing',
		incomplete: (fields: string) =>
			`Some details are still missing: ${fields}. Add them first under “Edit details”.`,
		refile: (title: string, folder: string) => `File “${title}” in ${folder}`,
		refileText: 'This folder needs a little more:',
		text: 'Search in content',
		textState: {
			pending: 'The text is being read',
			stored: 'Possible',
			empty: 'Not possible: the file has no text, perhaps it is a scan',
			unsupported: 'Not possible with this file format',
			failed: 'Not possible: the file could not be read'
		},
		keywords: 'Keywords',
		keywordsHint: 'Separated by commas',
		classification: 'Confidentiality',
		keepUntil: 'Keep until',
		folder: 'Folder',
		folderHint: 'The access rules of the new folder apply.',
		access: 'Access',
		accessOwn: 'Has its own access list',
		accessFolder: 'Like its folder',
		accessPrivate: 'Only you',
		metadata: 'More details',
		metadataName: 'Name',
		metadataValue: 'Value',
		addMetadata: 'Add detail',
		metadataTwice: 'Two details have the same name.',
		remove: 'Delete document',
		removeText: (title: string) =>
			`Delete “${title}” with all its versions? This cannot be undone.`,
		blocked: 'The document must be kept until its deadline and cannot be deleted yet.',
		locked: 'The document is not open for changes.',
		to: {
			in_use: 'Put in use',
			archived: 'Archive',
			deletable: 'Release for deletion',
			draft: 'Back to draft'
		} satisfies Record<Status, string>,
		reopen: 'Put back in use',
		keep: 'Withdraw release',
		consequence: {
			in_use: 'Everybody with access to its folder can see the document.',
			archived: 'The document can still be read, but no longer changed.',
			deletable: 'Only the owner and those who manage the folder still see the document.',
			draft: ''
		} satisfies Record<Status, string>,
		commentField: 'Comment'
	},

	access: {
		title: (name: string) => `Access to ${name}`,
		rule: 'Only one list applies: the nearest one on the way up from the document.',
		who: 'Who has access?',
		inheritFolder: (name: string) => `The same people as in ${name}`,
		inheritTop: 'Nobody except administrators',
		inheritDocument: 'The same people as in its folder',
		inheritUnfiled: 'Only the owner',
		own: 'Only these people and groups',
		listed: 'Own list',
		inherits: 'No list of its own',
		appliesHere: 'applies here',
		column: { name: 'Name', kind: 'Kind', level: 'Right' },
		kind: { user: 'Person', group: 'Group', anyone: 'Everybody' },
		anyone: 'Everybody with an account',
		add: 'Add person or group',
		addAction: 'Add',
		empty: 'Nobody is listed yet, so nobody has access.',
		explain: {
			view: 'Read and download documents',
			edit: 'Also file and change documents, and create folders',
			manage: 'Also give access, and rename, move, or delete the folder'
		} satisfies Record<Level, string>,
		save: 'Save access',
		losing: 'With this list you can no longer manage access here.',
		saveAnyway: 'Save anyway',
		saved: 'Access saved.',
		removeName: (name: string) => `Remove ${name}`,
		levelOf: (name: string) => `Right of ${name}`
	},

	types: {
		title: 'Document types',
		intro:
			'A type says which details belong to a document. On each folder, you decide which types may be filed there.',
		none: 'There are no document types yet.',
		create: 'Create type',
		editTitle: (name: string) => `Edit ${name}`,
		name: 'Name',
		fields: 'Details',
		fieldsHint: 'Only demand what is really always known. The rest can be optional.',
		noFields: 'No details',
		newField: 'New detail',
		addField: 'Add detail',
		label: 'Label',
		kind: 'Kind',
		kinds: {
			text: 'Text',
			number: 'Number',
			date: 'Date',
			boolean: 'Yes or no',
			choice: 'Choice'
		},
		options: 'Options',
		optionsHint: 'One per line',
		required: 'Required',
		up: 'Move up',
		down: 'Move down',
		yesNo: (value: string): string => (value === 'true' ? 'Yes' : 'No'),
		notRetroactive:
			'Existing documents stay as they are until someone changes their details or moves them.',
		exists: 'There is already a type with this name.',
		remove: 'Delete type',
		removeText: (name: string) => `Delete the document type “${name}”?`,
		inUse: 'This type is still used: by documents, by folders, or in the retention plan.'
	},

	search: {
		title: 'Search',
		text: 'Words in the document',
		hint: 'Finds words in titles, details, and content, also inside longer words. Put them in quotes to find exactly what you type.',
		submit: 'Search',
		type: 'Type',
		status: 'Status',
		folder: 'Folder',
		all: 'All',
		filed: 'Filed',
		filter: 'Narrow down',
		range: { from: 'from', to: 'to' },
		clear: 'Clear search',
		found: (n: number) => count(n, 'document found', 'documents found'),
		none: 'Nothing found.',
		noneHint:
			'Try fewer or shorter words. Scanned pages without text are only found by title and details.',
		years: 'Narrow down by year',
		pages: 'More results',
		page: (n: number, of: number) => `Page ${n} of ${of}`,
		previous: 'Previous',
		next: 'Next'
	},

	users: {
		title: 'Users and groups',
		create: 'New user',
		column: { name: 'Name', groups: 'Groups', account: 'Account' },
		administrator: 'Administers Strata',
		active: 'Active',
		disabled: 'Disabled',
		service: 'Service',
		viaSso: 'through your organization',
		noSignIn: 'cannot sign in yet',
		note: 'Administrators do not automatically see other people’s documents. Accounts are disabled, not deleted, so that the history stays readable.',
		editTitle: (name: string) => `Edit ${name}`,
		name: 'User name',
		displayName: 'Name',
		password: 'Password',
		newPassword: 'New password',
		newPasswordHint: 'Leave empty to keep it. A new one signs the person out everywhere.',
		administratorField: 'Administers Strata',
		disabledField: 'Disabled: cannot sign in and is signed out everywhere',
		ssoSubject: 'Identifier at the sign-in service',
		ssoHint: 'The “sub” of the person, to link an existing account.',
		exists: 'This name is taken.',
		lastAdministrator: 'At least one active administrator must remain.',
		groups: 'Groups',
		createGroup: 'New group',
		groupName: 'Name of the group',
		members: (n: number) => (n === 0 ? 'Nobody' : count(n, 'person', 'people')),
		membersOf: (name: string) => `Members of ${name}`,
		fromSso: 'through your organization',
		removeGroup: 'Delete group',
		groupInUse: 'This group still has access somewhere. Remove it there first.',
		noGroups: 'No groups yet. With groups you give several people access at once.'
	},

	account: {
		title: 'Your account',
		signedInAs: (name: string) => `Signed in as ${name}`,
		language: 'Language',
		password: 'Change password',
		current: 'Current password',
		next: 'New password',
		submit: 'Change password',
		note: 'This signs you out on all other devices and removes your API tokens.',
		done: 'Password changed.',
		wrong: 'The current password is wrong.'
	}
};

export type Messages = typeof en;
