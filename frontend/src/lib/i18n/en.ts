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
		intro:
			'Create the first account. It administers users, groups, and folders. You can change the language below.',
		code: 'Setup code',
		codeHint:
			'It is in the server’s log, in the line “Setup code”, unless the operator chose one in the configuration.',
		name: 'User name',
		nameHint: 'Lower-case letters, digits, and . _ - @. It cannot be changed later.',
		displayName: 'Your name',
		password: 'Password',
		passwordHint: 'At least 12 characters',
		submit: 'Create account',
		wrongCode:
			'This setup code is wrong. Unless the operator chose one, there is a new one at every start of the server.',
		alreadyDone: 'Strata is already set up. Sign in instead.',
		progress: (step: number, steps: number) => `Step ${step} of ${steps}`,
		next: 'Save and continue',
		skip: 'Skip',
		finish: 'Open Strata',
		steps: {
			people: {
				title: 'Who works with you?',
				intro: 'Groups save you from naming everybody one by one later. You can also do this later.'
			},
			folder: {
				title: 'Your first folder',
				intro: 'Documents are filed in folders, and folders decide who sees them.'
			},
			types: {
				title: 'What do you file?',
				intro:
					'A document type says which details belong to a document, so that you can search for them. Everything can be changed later.'
			},
			done: { title: 'Strata is ready', intro: 'Three things for whoever runs it:' }
		},
		afterwards: [
			'Keep a copy of the operator key outside this machine. Without it, encrypted documents are lost, even with a backup.',
			'Set up regular backups. Nothing is backed up until you do. The page “Operations” shows the state.',
			'Before others use Strata over the network, put HTTPS in front of it.'
		],
		group: 'Name of a group',
		groupHint: 'For example a team or department',
		withMe: 'I belong to it as well',
		person: (n: number) => `Person ${n}`,
		theirName: 'Name',
		theirPassword: 'First password',
		theirPasswordHint:
			'At least 12 characters. Hand it over in person; it can be changed after signing in.',
		addPerson: 'Add a person',
		removePerson: (n: number) => `Remove person ${n}`,
		nameTaken: 'This name is taken already. Choose another one.',
		folderExample: 'Invoices',
		foldersExist: (names: string) => `There are already: ${names}`,
		whoWorks: 'Who files documents there?',
		onlyMe: 'Only me',
		whoHint: 'You manage the folder in any case.',
		whichTypes: 'Start with these types',
		typesExist: (names: string) => `There are already: ${names}`,
		templates: {
			invoice: {
				name: 'Invoice',
				fields: {
					supplier: 'Supplier',
					number: 'Invoice number',
					date: 'Invoice date',
					amount: 'Amount',
					due: 'Due'
				}
			},
			contract: {
				name: 'Contract',
				fields: { partner: 'Partner', start: 'Start', end: 'End', notice: 'Notice period' }
			},
			letter: {
				name: 'Letter',
				fields: { sender: 'Sender', date: 'Date', reference: 'Reference' }
			}
		}
	},

	nav: {
		folders: 'Folders',
		open: 'Show menu',
		close: 'Hide menu',
		unfiled: 'Without folder',
		types: 'Document types',
		search: 'Search',
		users: 'Users and groups',
		account: 'Your account',
		tasks: 'Your tasks',
		notifications: 'Notifications',
		flows: 'Flows',
		connections: 'Connections',
		operations: 'Operations',
		expand: (name: string) => `Show folders in ${name}`,
		collapse: (name: string) => `Hide folders in ${name}`,
		skip: 'Skip to content'
	},

	start: {
		title: 'No folders yet',
		admin:
			'Documents are filed in folders, and folders decide who sees them. Create the first one.',
		guide: 'Continue the guided setup',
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
		export: 'Export folder',
		exporting: 'The export is being downloaded. It contains what you may view in this folder.',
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
			empty: 'Not possible: the file has no text, or it could not be recognized',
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
		startFlow: 'Start a flow',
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
			'Try fewer or shorter words. Scans and photos with text that could not be recognized are only found by title and details.',
		years: 'Narrow down by year',
		pages: 'More results',
		page: (n: number, of: number) => `Page ${n} of ${of}`,
		previous: 'Previous',
		next: 'Next'
	},

	flows: {
		title: 'Flows',
		intro:
			'A flow does by itself what you would otherwise do by hand, for example asking for approval and then filing.',
		none: 'There are no flows yet that you may use.',
		create: 'New flow',
		import: 'Import flows',
		exportAll: 'Export all',
		column: { name: 'Flow', state: 'State', rights: 'Uses the rights of' },
		on: 'On',
		off: 'Off',
		needsWork: 'Has to be corrected',
		didNotStart: 'Did not start',
		nobody: 'nobody',
		templates: {
			title: 'What should the flow do?',
			empty: { name: 'Something of my own', text: 'Start with an empty flow.' },
			approval: {
				name: 'Approve large amounts',
				text: 'Asks for approval if an amount is over a limit, then moves the document.',
				instructions: 'May we pay this?',
				rejected: 'An invoice was not approved.'
			},
			review: {
				name: 'Have a document checked',
				text: 'You start it yourself. Somebody approves the document, and it is archived.',
				instructions: 'Is this right?',
				rejected: 'A document was not approved.'
			},
			inbox: {
				name: 'Announce what comes in',
				text: 'Tells a group when there is a new document in a folder.',
				message: 'There is a new document.'
			},
			reminder: {
				name: 'Send a reminder regularly',
				text: 'Tells people something, every Monday for example.',
				message: 'Please look through the inbox.'
			}
		},
		editor: {
			newTitle: 'New flow',
			name: 'Name of the flow',
			save: 'Save',
			saved: 'Flow saved.',
			unsaved: 'Not saved yet',
			leave: 'Your changes to the flow are not saved. Leave anyway?',
			turnOn: 'Switch on',
			turnOff: 'Switch off',
			saveAndTurnOn: 'Save and switch on',
			turnedOn: 'The flow is on.',
			turnedOff: 'The flow is off. Runs that have started go on.',
			start: 'Start now',
			runs: 'Runs',
			access: 'Access',
			export: 'Export',
			remove: 'Delete flow',
			removeText: (name: string) => `Delete the flow “${name}”? Its unfinished runs are canceled.`,
			view: 'View',
			picture: 'Diagram',
			list: 'List',
			readOnly: 'You may start this flow, but not change it.',
			rights: (name: string) =>
				`The flow uses the rights of ${name}. If you change what it does, it uses yours from then on.`,
			rightsOwn: 'The flow uses your rights.',
			rightsNew: 'The flow will use your rights. It can do nothing you cannot do yourself.',
			rightsNobody: 'Nobody is responsible for this flow, so it cannot do anything.',
			takeOver: 'Use my rights',
			takenOver: 'The flow now uses your rights.',
			problems: (n: number) =>
				n === 1 ? 'One thing is still missing' : `${n} things are still missing`,
			hints: 'Worth a look',
			triggerProblem: (time: string) => `On ${time}, the flow did not start:`,
			conflict: 'Somebody else has saved in the meantime',
			conflictText: (name: string) =>
				`${name} has saved this flow since you opened it. You can look at that version and lose your changes, or save yours as the newest one.`,
			conflictLoad: 'Show the other version',
			conflictSave: 'Save mine anyway',
			zoomIn: 'Zoom in',
			zoomOut: 'Zoom out',
			fit: 'Show everything',
			zoom: 'Size of the diagram'
		},
		node: {
			settings: 'Settings',
			remove: 'Remove step',
			next: 'What comes next?',
			nothing: 'Nothing, this way ends here.',
			add: 'Add a step',
			addAfter: (title: string, exit: string) =>
				exit ? `Add a step after “${title}”, if ${exit}` : `Add a step after “${title}”`,
			addTitle: 'What should happen next?',
			addStart: 'Add another start',
			existing: 'Or go on with a step that is already there',
			cut: (title: string) => `Do not go on with “${title}”`,
			goTo: (title: string) => `Show “${title}”`,
			incomplete: 'incomplete'
		},
		exit: { true: 'Yes', false: 'No', approved: 'Approved', rejected: 'Rejected' },
		kinds: {
			approval: { name: 'Get approval', text: 'Somebody approves or rejects.' },
			condition: { name: 'Check something', text: 'Goes on differently, depending on the answer.' },
			move: { name: 'Move', text: 'Puts the document into another folder.' },
			set_metadata: { name: 'Fill in details', text: 'Sets or clears details of the document.' },
			change_status: { name: 'Change the status', text: 'For example to “Archived”.' },
			notify: { name: 'Tell somebody', text: 'Sends people or groups a notification.' },
			call: { name: 'Ask another system', text: 'Calls a system that is connected to Strata.' }
		},
		trigger: {
			question: 'When does it start?',
			manual: 'When somebody starts it',
			filed: 'When a document is filed',
			status_changed: 'When the status changes',
			schedule: 'At certain times',
			manualHint: 'Everybody who may start the flow can do that, here or at a document.',
			filedHint:
				'Drafts of other people do not start it, because nobody else can see them yet. To catch those as well, choose “When the status changes” to “In use”.',
			folder: 'In which folder?',
			anyFolder: 'Any folder',
			subfolders: 'Also in the folders in it',
			type: 'Which type?',
			anyType: 'Any type',
			from: 'From',
			to: 'To',
			anyStatus: 'Any status',
			at: 'Time',
			days: 'On which days?',
			daily: 'Every day',
			weekly: 'On certain weekdays',
			monthly: 'On certain days of the month',
			monthlyHint: 'In shorter months, the last day counts.',
			zone: 'Time zone',
			about: 'What is it about?',
			once: 'No document, it runs just once',
			each: 'Every document in a folder',
			filter: 'Only those that match this filter',
			filterHint: 'Written as in the search API, for example status:draft'
		},
		weekdays: {
			monday: 'Monday',
			tuesday: 'Tuesday',
			wednesday: 'Wednesday',
			thursday: 'Thursday',
			friday: 'Friday',
			saturday: 'Saturday',
			sunday: 'Sunday'
		},
		words: {
			in: (folder: string) => `in ${folder}`,
			anywhere: 'in any folder',
			into: (folder: string) => `to ${folder}`,
			become: (status: string) => `to “${status}”`,
			was: (status: string) => `from “${status}”`,
			at: (days: string, time: string) => `${days}, ${time}`,
			monthDays: (days: number[]) => `on day ${days.join(', ')} of the month`,
			each: (folder: string) => `for every document in ${folder}`,
			cleared: 'cleared',
			or: (names: string[]) =>
				names.length < 2 ? names.join('') : `${names.slice(0, -1).join(', ')} or ${names.at(-1)}`,
			and: (names: string[]) =>
				names.length < 2 ? names.join('') : `${names.slice(0, -1).join(', ')} and ${names.at(-1)}`,
			by: (names: string) => `from ${names}`,
			within: (days: number) => (days === 1 ? 'within a day' : `within ${days} days`),
			open: 'still to be chosen'
		},
		folder: 'Folder',
		choose: 'Please choose',
		gone: (name: string) => `${name} (not available)`,
		people: {
			who: 'Who?',
			assignees: 'Who decides?',
			assigneesHint:
				'The first answer counts. They need access to the document themselves, this does not give it to them.',
			add: 'Add a person or group',
			none: 'Nobody yet'
		},
		approval: {
			instructions: 'What should they decide?',
			due: 'How many days do they have?',
			dueHint: 'Leave empty if there is no hurry.',
			escalate: 'Who may decide as well after that?'
		},
		details: {
			intro: 'Other details stay as they are.',
			detail: 'Detail',
			value: 'New value',
			clear: 'Clear this detail',
			add: 'Another detail',
			other: 'Another detail …',
			otherName: 'Its name',
			insert: 'Insert a value',
			insertHint: 'The gap is filled when the flow runs.'
		},
		status: { to: 'New status', comment: 'Comment for the history' },
		notify: {
			text: 'Text',
			hint: 'The document is linked for everybody who may view it. Do not put anything here that not all of them should know.'
		},
		call: {
			connection: 'System',
			none: 'There is no connection that you may use. Administrators can set one up.',
			method: 'What should it do?',
			methods: {
				get: 'Look something up (GET)',
				post: 'Send something (POST)',
				put: 'Replace something (PUT)',
				patch: 'Change something (PATCH)',
				delete: 'Delete something (DELETE)'
			},
			path: 'Address within the system',
			pathHint: (url: string) => `Continues ${url}`,
			body: 'What is sent',
			bodyHint: 'Names as the other system expects them.',
			bodyOther: 'This content is more complex than can be edited here. It is kept as it is.',
			key: 'Name',
			value: 'Value',
			add: 'Add a value',
			save: 'Keep from the answer',
			saveHint:
				'Kept values can be used in later steps. The place is written like terms.0.limit: names and positions, separated by dots.',
			saveName: 'Keep as',
			savePlace: 'Place in the answer',
			addSave: 'Keep a value'
		},
		condition: {
			field: 'What is checked?',
			basics: 'Document',
			kept: 'Kept values',
			operator: 'How?',
			value: 'With what?',
			missing:
				'If the document does not have this detail, the run stops. Check first whether it “is filled in” if that can happen.',
			operators: {
				equals: 'is',
				not_equals: 'is not',
				greater_than: 'is greater than',
				at_least: 'is at least',
				less_than: 'is less than',
				at_most: 'is at most',
				exists: 'is filled in'
			},
			dates: {
				equals: 'is on',
				not_equals: 'is not on',
				greater_than: 'is after',
				at_least: 'is on or after',
				less_than: 'is before',
				at_most: 'is on or before',
				exists: 'is filled in'
			}
		},
		fields: {
			title: 'Title',
			owner: 'Owner',
			doc_type: 'Type',
			team: 'Team',
			folder: 'Folder',
			status: 'Status',
			document: 'ID of the document'
		},
		keptValue: (name: string) => `Kept value “${name}”`,
		problem: {
			name: 'The flow needs a name.',
			noTrigger: 'The flow needs a start.',
			time: 'Choose a time.',
			folder: 'Choose a folder.',
			values: 'Choose which details to fill in.',
			people: 'Choose at least one person or group.',
			text: 'Write what you want to tell them.',
			connection: 'Choose a system.',
			path: 'The address has to start with “/”.',
			keep: 'To keep a value, give it a name of letters and digits, and its place in the answer.',
			keyless: 'Every value needs a name.',
			field: 'Choose what to check.',
			value: 'Say what to compare it with.',
			comparable: 'Only numbers and dates can be larger or smaller.',
			gap: 'A gap in double braces has a name that does not exist.',
			unknownFolder: 'This folder does not exist, or you have no access to it.',
			unknownType: 'This document type no longer exists.',
			unknownPerson: 'Somebody chosen here no longer has an account, or the group is gone.',
			unreachable: 'Nothing leads here, so this never happens.',
			noStep: 'Nothing happens after this start yet.',
			noDocument: 'This start is not about a document, but a later step needs one.'
		},
		startDialog: {
			title: (name: string) => `Start “${name}”`,
			pick: 'Start a flow',
			which: 'Which flow?',
			none: 'There is no flow that you could start by hand.',
			trigger: 'Where should it start?',
			document: 'For which document?',
			without: 'Without a document',
			search: 'Search for a document',
			searchHint: 'Words in its title or content',
			noHits: 'Nothing found.',
			action: 'Start',
			started: 'The flow has started.'
		},
		accessDialog: {
			title: (name: string) => `Access to “${name}”`,
			run: 'Who may start it and see its runs?',
			edit: 'Who may also change it?',
			hint: 'What a flow shows about a document only appears for those who may view the document.',
			losing: 'With this, you can no longer change the flow yourself.'
		},
		importDialog: {
			file: 'Exported file',
			conflict: 'If a flow is already there',
			fail: 'Import nothing',
			skip: 'Keep the one that is there',
			replace: 'Replace it',
			note: 'Imported flows are off until you have looked at them.',
			unreadable: 'This is not a file with exported flows.',
			exists: 'At least one of these flows is already there. Choose what should happen to it.',
			done: (n: number) => (n === 1 ? 'One flow imported.' : `${n} flows imported.`)
		}
	},

	runs: {
		title: (name: string) => `Runs of “${name}”`,
		none: 'This flow has not run yet.',
		noneLike: 'There are no such runs.',
		all: 'All',
		column: { started: 'Started', by: 'By', state: 'State', steps: 'Steps' },
		schedule: 'Schedule',
		older: 'Older runs',
		status: {
			running: 'Running',
			waiting: 'Waits for a decision',
			completed: 'Done',
			failed: 'Stopped',
			canceled: 'Canceled'
		},
		runTitle: (time: string) => `Run of ${time}`,
		back: 'All runs',
		document: 'Document',
		noDocument: 'Not about a document',
		withheld:
			'You see which steps were taken, but not the document or anything about it, because you may not view it.',
		rights: 'Uses the rights of',
		steps: 'What happened',
		cancel: 'Cancel run',
		cancelText: 'Stop this run? What it has done so far stays as it is.',
		next: 'The next step is being worked on.',
		waiting: (names: string, n: number) =>
			n === 1
				? `It goes on as soon as ${names} decides.`
				: `It goes on as soon as one of them decides: ${names}.`,
		retry: (attempts: number, time: string) =>
			`The next step has not worked ${attempts === 1 ? 'once' : `${attempts} times`} so far. It is tried again at ${time}.`,
		did: {
			triggered: 'Started',
			executed: 'Done',
			already: 'Was already so',
			answered: (status: string) => `The other system answered with ${status}`,
			approved: (name: string) => `Approved by ${name}`,
			rejected: (name: string) => `Rejected by ${name}`,
			failed: 'This did not work',
			decided: (answer: string, field: string, value: string) => `${answer}: ${field} is ${value}`,
			decidedMissing: (answer: string, field: string) => `${answer}: ${field} is not filled in`
		},
		reasons: {
			missing: (field: string) =>
				`${field} is not filled in. Fill it in and start the flow again, or check first whether it is there.`,
			compare: (field: string) => `${field} is neither a number nor a date that could be compared.`,
			noDocument: 'This step needs a document, but the run is not about one.',
			gone: 'The document is gone, or the person whose rights the flow uses may no longer view it.',
			person:
				'The person whose rights the flow uses no longer has an active account. Somebody else has to take the flow on.',
			nobody: 'Nobody is responsible for the flow.',
			unreachable: 'The server cannot be reached at the moment.',
			other: (status: string) => `The other system refused and answered with ${status}.`,
			connection: 'The connection to the other system does not work at the moment.',
			details: 'The document lacks details that its type or the folder asks for.',
			types: 'The folder does not take documents of this type.',
			server: (text: string) => `The server said: ${text}`
		}
	},

	tasks: {
		title: 'Your tasks',
		none: 'Nobody is waiting for you.',
		noneHint: 'Here you find what flows ask you to decide.',
		due: (date: string) => `By ${date}`,
		overdue: (date: string) => `Overdue since ${date}`,
		since: (date: string) => `Since ${date}`,
		question: 'Approval',
		from: (flow: string) => `Asked by the flow “${flow}”`,
		comment: 'Comment',
		commentHint: 'Everybody who may see this run and the document can read it.',
		approve: 'Approve',
		reject: 'Reject',
		approved: 'You have approved.',
		rejected: 'You have rejected.',
		tooLate: 'Somebody else was faster, or the run has been canceled.',
		closed: {
			approved: (name: string, time: string) => `${name} approved on ${time}.`,
			rejected: (name: string, time: string) => `${name} rejected on ${time}.`,
			canceled: 'The run was canceled, so there is nothing to decide any more.'
		},
		noDocument: 'This is not about a document.',
		noAccess:
			'You may not view the document. Ask somebody who manages its folder for access before you decide.',
		toDocument: 'Open document',
		count: (n: number) => (n === 1 ? '1 task' : `${n} tasks`)
	},

	notifications: {
		title: 'Notifications',
		none: 'There is nothing new.',
		readAll: 'Mark all as read',
		unread: 'New',
		count: (n: number) => `${n} new`,
		older: 'Older',
		kind: {
			message: (subject: string) => subject,
			task: (subject: string) => `Your decision is needed: ${subject}`,
			task_overdue: (subject: string) => `Your decision is overdue: ${subject}`,
			task_escalated: (subject: string) => `Overdue, and now you may decide as well: ${subject}`,
			retention: (subject: string) => `A retention period ends: ${subject}`
		},
		toTask: 'Decide',
		hidden: 'About a document that you may not view'
	},

	operations: {
		title: 'Operations',
		refresh: 'Refresh',
		attention: 'This needs attention',
		allWell: 'Everything is running, and there is a recent backup.',
		concerns: {
			storageUnavailable: 'The storage for files does not answer. Documents cannot be opened.',
			backupsUnreadable: 'The directory for backups cannot be read.',
			backupFailed: 'The last scheduled backup failed.',
			noBackup: 'There is no backup yet. Make one now; docs/operations.md says how.',
			backupOld: 'The last backup is too old.',
			backupIncomplete:
				'The last backup is incomplete, because stored files are missing or damaged. “verify” names them.',
			storageFull: 'There is little space left.',
			engineMissing: 'The workflow engine does not answer. Flows are not running.',
			versionsDiffer: 'Server and workflow engine have different versions. Upgrade both.',
			textsFailed: 'Some documents could not be read for the search.',
			mailsFailed: 'E-mails could not be sent.',
			retentionExpired:
				'There are documents whose retention period is over. Those responsible have been told.'
		},
		backups: 'Backup',
		lastBackup: 'Last backup',
		never: 'None yet',
		documents: (n: number) => count(n, 'document', 'documents'),
		failure: 'Last failure',
		schedule: 'Schedule',
		daily: (at: string, zone: string) => `Every day at ${at} (${zone})`,
		keep: (n: number) => `The newest ${n} are kept.`,
		noSchedule: 'No automatic backup',
		noScheduleHint: 'The operator sets STRATA_BACKUP_AT for that.',
		stored: 'Backups there are',
		keyHint:
			'The operator key is not part of a backup. Without it, encrypted documents cannot be restored: keep a copy somewhere else.',
		work: 'In the background',
		texts: 'Reading texts for the search',
		mails: 'E-mails',
		retention: 'Retention periods',
		workState: (waiting: number, failed: number) =>
			waiting || failed ? `${waiting} waiting, ${failed} failed` : 'Nothing waiting',
		noRecognition: 'Scans are not read: text recognition is not set up.',
		noMails: 'No mail server is set up.',
		expired: (n: number) =>
			n ? `${count(n, 'document', 'documents')} past the deadline` : 'Nothing due',
		retentionHint:
			'Strata checks this every hour and tells those responsible. It does not delete anything by itself.',
		retryTexts: 'Read failed documents again',
		retryMails: 'Send failed e-mails again',
		retrying: 'This runs in the background now.',
		textless: 'Documents without searchable text',
		textlessHint: 'They are found by title and details only, not by what they say.',
		document: 'Document',
		reason: 'Why',
		reasons: {
			failed: 'Could not be read',
			empty: 'Has no text that could be recognized',
			unsupported: 'File format cannot be read'
		},
		others: (n: number) =>
			n === 1
				? 'One more that is not listed here, for example because you have no access.'
				: `${n} more that are not listed here, for example because you have no access.`,
		storage: 'Storage',
		documentCount: 'Documents',
		files: (name: string) => `Files (${name})`,
		used: (files: string, size: string) => `${files} files, ${size}`,
		free: (size: string) => `${size} free`,
		unavailable: 'Does not answer',
		database: 'Database',
		version: 'Version',
		server: 'Server',
		engine: 'Workflow engine',
		noEngine: 'Does not answer',
		upgradeHint: 'Before an upgrade, make a backup. The steps are in docs/operations.md.'
	},

	connections: {
		title: 'Connections',
		intro:
			'Flows can only call systems that are set up here. What Strata identifies itself with is kept encrypted, is sent to this address only, and is never shown again.',
		none: 'There are no connections yet.',
		create: 'Set up connection',
		editTitle: (name: string) => `Edit ${name}`,
		name: 'Name',
		nameHint: 'Lower-case letters, digits, _ and -. It cannot be changed later.',
		url: 'Address',
		urlHint: 'For example https://erp.example.org/api',
		private: 'Is in the internal network',
		privateHint:
			'Also allows unencrypted addresses. Only for systems you trust: flows can then reach into the network that Strata is in.',
		access: 'Whose flows may use it?',
		secrets: 'Secrets',
		secretsHint: 'Sent along as headers, for example Authorization with the value “Bearer …”.',
		header: 'Header',
		value: 'Value',
		stored: 'stored',
		addSecret: 'Add a secret',
		moved: 'The address now leads to another system. For safety, enter the secrets again.',
		remove: 'Remove connection',
		removeText: (name: string) => `Remove “${name}”? Flows that use it stop at that step.`,
		exists: 'There is already a connection with this name.',
		column: { name: 'Name', url: 'Address', access: 'For flows of' }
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
		email: 'E-mail',
		emailHint: 'For notifications, if a mail server is set up.',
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
