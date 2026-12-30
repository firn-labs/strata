import type { Messages } from './en';

const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

export const de: Messages = {
	language: 'Deutsch',
	cancel: 'Abbrechen',
	save: 'Speichern',
	close: 'Schließen',
	edit: 'Bearbeiten',
	remove: 'Entfernen',
	more: 'Mehr',
	loading: 'Wird geladen …',
	optional: 'freiwillig',
	status: {
		draft: 'Entwurf',
		in_use: 'In Gebrauch',
		archived: 'Archiviert',
		deletable: 'Zum Löschen freigegeben'
	},
	classification: {
		public: 'Öffentlich',
		internal: 'Intern',
		confidential: 'Vertraulich',
		strictly_confidential: 'Streng vertraulich'
	},
	level: { view: 'Ansehen', edit: 'Bearbeiten', manage: 'Verwalten' },

	errors: {
		offline: 'Der Server ist nicht erreichbar. Prüfe deine Verbindung und versuche es noch einmal.',
		forbidden: 'Dazu hast du kein Recht.',
		notFound: 'Das gibt es nicht, oder du hast keinen Zugriff darauf.',
		conflict:
			'Das passt nicht zum aktuellen Stand. Lade die Seite neu und versuche es noch einmal.',
		tooLarge: 'Die Datei ist größer, als diese Installation annimmt.',
		invalid: 'Der Server hat diese Eingabe nicht angenommen.',
		server: 'Der Server konnte das nicht ausführen. Der Grund steht in seinem Protokoll.',
		details: (text) => `Server: ${text}`,
		pageNotFound: 'Seite nicht gefunden',
		toStart: 'Zur Startseite'
	},

	signIn: {
		title: 'Anmelden',
		name: 'Benutzername',
		password: 'Passwort',
		submit: 'Anmelden',
		sso: 'Mit Firmenkonto anmelden',
		forgotten: 'Passwort vergessen? Wer Strata verwaltet, kann dir ein neues geben.',
		wrong: 'Benutzername oder Passwort ist falsch.',
		blocked: 'Zu viele Fehlversuche. Versuche es in einer Minute noch einmal.',
		ssoFailed:
			'Die Anmeldung mit dem Firmenkonto hat nicht geklappt. Versuche es noch einmal oder frage, wer Strata verwaltet.',
		signOut: 'Abmelden'
	},

	setup: {
		title: 'Strata einrichten',
		intro: 'Lege das erste Konto an. Es verwaltet Benutzer, Gruppen und Ordner.',
		code: 'Einrichtungscode',
		codeHint: 'Steht im Protokoll des Servers, in der Zeile „Setup code“.',
		name: 'Benutzername',
		nameHint: 'Kleinbuchstaben, Ziffern und . _ - @. Lässt sich später nicht ändern.',
		displayName: 'Dein Name',
		password: 'Passwort',
		passwordHint: 'Mindestens 12 Zeichen',
		submit: 'Konto anlegen',
		wrongCode:
			'Dieser Einrichtungscode ist falsch. Der Server schreibt bei jedem Start einen neuen.',
		alreadyDone: 'Strata ist schon eingerichtet. Melde dich stattdessen an.'
	},

	nav: {
		folders: 'Ordner',
		open: 'Ordner anzeigen',
		close: 'Ordner ausblenden',
		unfiled: 'Ohne Ordner',
		types: 'Dokumenttypen',
		search: 'Suche',
		users: 'Benutzer und Gruppen',
		account: 'Dein Konto',
		expand: (name) => `Ordner in ${name} anzeigen`,
		collapse: (name) => `Ordner in ${name} ausblenden`,
		skip: 'Zum Inhalt springen'
	},

	start: {
		title: 'Noch keine Ordner',
		admin: 'Dokumente liegen in Ordnern, und Ordner bestimmen, wer sie sieht. Lege den ersten an.',
		member:
			'Dir hat noch niemand Zugriff auf einen Ordner gegeben. Du kannst Dokumente ohne Ordner ablegen.'
	},

	folder: {
		create: 'Neuer Ordner',
		createTitle: 'Neuer Ordner',
		name: 'Name',
		nameInvalid: 'Der Name darf nicht leer sein und kein „/“ enthalten.',
		location: 'Liegt in',
		topLevel: 'Oberste Ebene',
		closed:
			'Ein neuer Ordner auf der obersten Ebene ist für alle anderen geschlossen, bis du Zugriff vergibst.',
		change: 'Umbenennen oder verschieben',
		remove: 'Ordner löschen',
		removeText: (name) => `Den Ordner „${name}“ löschen? Das geht nur, solange er leer ist.`,
		notEmpty: 'Der Ordner enthält noch etwas, vielleicht Dokumente, die du nicht siehst.',
		exists: 'Hier gibt es schon einen Ordner mit diesem Namen.',
		access: 'Zugriff',
		subfolders: 'Ordner hierin',
		types: 'Dokumenttypen festlegen',
		typesTitle: (name) => `Was gehört in ${name}?`,
		typesQuestion: 'Dieser Ordner nimmt',
		typesInherit: (name) => `dasselbe wie ${name}`,
		typesAny: 'alle Dokumente',
		typesOnly: 'nur diese Typen',
		typesHint:
			'Gilt auch für Ordner darin, die nichts Eigenes festlegen, und nur für neu Abgelegtes und Geändertes.',
		takes: (types) => `Nimmt nur: ${types}`,
		noAccess: 'Du siehst diesen Ordner nur, weil du Zugriff auf einen Ordner darin hast.'
	},

	documents: {
		title: 'Titel enthält',
		status: 'Status',
		allStatuses: 'Alle',
		preview: 'Vorschau',
		column: { title: 'Dokument', status: 'Status', owner: 'Besitzer', updated: 'Geändert' },
		versions: (n) => count(n, 'Fassung', 'Fassungen'),
		noContent: 'Noch keine Datei',
		open: 'Öffnen',
		empty: 'Hier liegt noch nichts',
		emptyFiling: 'Ziehe Dateien hierher oder wähle sie aus.',
		emptyReading: 'Du kannst in diesem Ordner lesen, aber nichts ablegen.',
		noMatch: 'Kein Dokument passt zum Filter.',
		clearFilter: 'Filter zurücksetzen',
		unfiledIntro:
			'Dokumente ohne Ordner siehst nur du. Verschiebe sie in einen Ordner, um sie zu teilen.',
		moved: (title, folder) => `„${title}“ liegt jetzt in ${folder}.`,
		selectHint: 'Wähle ein Dokument, um es hier zu sehen.'
	},

	filing: {
		action: 'Dokumente ablegen',
		title: (folder) => `In ${folder} ablegen`,
		drop: (folder) => `Loslassen, um in ${folder} abzulegen`,
		more: 'Weitere Dateien hierher ziehen oder',
		choose: 'Dateien auswählen',
		documentTitle: 'Titel',
		ready: 'Bereit zum Ablegen',
		exists: 'Diesen Titel gibt es hier schon.',
		asVersion: (n) => `Als Fassung ${n} ablegen`,
		asNew: 'Als neues Dokument ablegen',
		sending: 'Wird übertragen',
		failed: 'Nicht abgelegt.',
		filed: 'Abgelegt',
		initialStatus: 'Status neuer Dokumente',
		draftHint: 'Entwurf, nur für mich sichtbar',
		noType: 'Ohne Typ',
		chooseType: 'Bitte wählen',
		submit: (n) => `${count(n, 'Datei', 'Dateien')} ablegen`,
		retry: 'Noch einmal versuchen',
		done: (n) => `${count(n, 'Datei', 'Dateien')} abgelegt.`,
		noFolders: 'Ganze Ordner lassen sich nicht ablegen, nur Dateien.',
		leave: 'Es werden noch Dateien übertragen. Trotzdem verlassen?'
	},

	preview: {
		label: 'Vorschau',
		none: 'Dieses Format lässt sich hier nicht anzeigen. Lade die Datei herunter, um sie zu öffnen.',
		empty: 'Dieses Dokument hat noch keine Datei.',
		tooLarge: (size) => `Die Datei ist groß (${size}).`,
		showAnyway: 'Trotzdem anzeigen',
		failed: 'Die Vorschau konnte nicht geladen werden.',
		locked: 'Dieses PDF ist mit einem Passwort geschützt. Lade es herunter, um es zu öffnen.',
		previous: 'Vorige Seite',
		next: 'Nächste Seite',
		page: (n, of) => `Seite ${n} von ${of}`,
		cut: 'Du siehst nur den Anfang. Lade die Datei für den Rest herunter.'
	},

	document: {
		back: (folder) => `Zurück zu ${folder}`,
		download: 'Herunterladen',
		newVersion: 'Neue Fassung',
		newVersionTitle: 'Neue Fassung ablegen',
		file: 'Datei',
		comment: 'Was hat sich geändert?',
		fileVersion: 'Fassung ablegen',
		versions: 'Fassungen',
		thickness: 'Je länger eine Fassung galt, desto dicker ist ihre Schicht.',
		version: (n) => `Fassung ${n}`,
		current: 'aktuell',
		restoredFrom: (n) => `Wiederhergestellt aus Fassung ${n}`,
		firstVersion: 'Erste Fassung',
		viewing: (n, of) => `Du siehst Fassung ${n} von ${of}.`,
		showCurrent: 'Aktuelle Fassung zeigen',
		restore: 'Diese Fassung wiederherstellen',
		restoreText: (n) =>
			`Fassung ${n} wird noch einmal als neueste abgelegt. Es geht nichts verloren.`,
		details: 'Angaben',
		editTitle: 'Angaben bearbeiten',
		titleField: 'Titel',
		statusField: 'Status',
		owner: 'Besitzer',
		type: 'Typ',
		typeHint: (types) => `Der Ordner nimmt nur: ${types}`,
		missing: 'fehlt',
		incomplete: (fields) =>
			`Es fehlen noch Angaben: ${fields}. Ergänze sie zuerst unter „Angaben bearbeiten“.`,
		refile: (title, folder) => `„${title}“ in ${folder} ablegen`,
		refileText: 'Für diesen Ordner fehlt noch etwas:',
		text: 'Suche im Inhalt',
		textState: {
			pending: 'Der Text wird gerade gelesen',
			stored: 'Möglich',
			empty: 'Nicht möglich: Die Datei enthält keinen Text, vielleicht ist sie ein Scan',
			unsupported: 'Nicht möglich bei diesem Dateiformat',
			failed: 'Nicht möglich: Die Datei ließ sich nicht lesen'
		},
		keywords: 'Schlagwörter',
		keywordsHint: 'Mit Kommas getrennt',
		classification: 'Vertraulichkeit',
		keepUntil: 'Aufbewahren bis',
		folder: 'Ordner',
		folderHint: 'Es gelten die Zugriffsregeln des neuen Ordners.',
		access: 'Zugriff',
		accessOwn: 'Hat eine eigene Liste',
		accessFolder: 'Wie der Ordner',
		accessPrivate: 'Nur du',
		metadata: 'Weitere Angaben',
		metadataName: 'Name',
		metadataValue: 'Wert',
		addMetadata: 'Angabe hinzufügen',
		metadataTwice: 'Zwei Angaben haben denselben Namen.',
		remove: 'Dokument löschen',
		removeText: (title) =>
			`„${title}“ mit allen Fassungen löschen? Das lässt sich nicht rückgängig machen.`,
		blocked:
			'Das Dokument muss bis zum Ende seiner Frist aufbewahrt werden und lässt sich noch nicht löschen.',
		locked: 'Das Dokument ist für Änderungen gesperrt.',
		to: {
			in_use: 'In Gebrauch nehmen',
			archived: 'Archivieren',
			deletable: 'Zum Löschen freigeben',
			draft: 'Zurück zum Entwurf'
		},
		reopen: 'Wieder in Gebrauch nehmen',
		keep: 'Freigabe zurücknehmen',
		consequence: {
			in_use: 'Alle mit Zugriff auf den Ordner können das Dokument sehen.',
			archived: 'Das Dokument lässt sich weiter lesen, aber nicht mehr ändern.',
			deletable: 'Nur noch der Besitzer und wer den Ordner verwaltet sehen das Dokument.',
			draft: ''
		},
		commentField: 'Kommentar'
	},

	access: {
		title: (name) => `Zugriff auf ${name}`,
		rule: 'Es gilt immer nur eine Liste: die nächste auf dem Weg vom Dokument nach oben.',
		who: 'Wer hat Zugriff?',
		inheritFolder: (name) => `Dieselben wie in ${name}`,
		inheritTop: 'Niemand außer denen, die Strata verwalten',
		inheritDocument: 'Dieselben wie im Ordner',
		inheritUnfiled: 'Nur der Besitzer',
		own: 'Nur diese Personen und Gruppen',
		listed: 'Eigene Liste',
		inherits: 'Keine eigene Liste',
		appliesHere: 'gilt hier',
		column: { name: 'Name', kind: 'Art', level: 'Recht' },
		kind: { user: 'Person', group: 'Gruppe', anyone: 'Alle' },
		anyone: 'Alle mit einem Konto',
		add: 'Person oder Gruppe hinzufügen',
		addAction: 'Hinzufügen',
		empty: 'Die Liste ist noch leer, also hat niemand Zugriff.',
		explain: {
			view: 'Dokumente lesen und herunterladen',
			edit: 'Auch ablegen, ändern und Ordner anlegen',
			manage: 'Auch Zugriff vergeben, Ordner umbenennen, verschieben und löschen'
		},
		save: 'Zugriff speichern',
		losing: 'Mit dieser Liste kannst du den Zugriff hier nicht mehr verwalten.',
		saveAnyway: 'Trotzdem speichern',
		saved: 'Zugriff gespeichert.',
		removeName: (name) => `${name} entfernen`,
		levelOf: (name) => `Recht von ${name}`
	},

	types: {
		title: 'Dokumenttypen',
		intro:
			'Ein Typ legt fest, welche Angaben zu einem Dokument gehören. In den Ordnern bestimmst du, welche Typen dort liegen dürfen.',
		none: 'Es gibt noch keine Dokumenttypen.',
		create: 'Typ anlegen',
		editTitle: (name) => `${name} bearbeiten`,
		name: 'Name',
		fields: 'Angaben',
		fieldsHint: 'Verlange nur, was wirklich immer bekannt ist. Der Rest kann freiwillig sein.',
		noFields: 'Keine Angaben',
		newField: 'Neue Angabe',
		addField: 'Angabe hinzufügen',
		label: 'Bezeichnung',
		kind: 'Art',
		kinds: {
			text: 'Text',
			number: 'Zahl',
			date: 'Datum',
			boolean: 'Ja oder Nein',
			choice: 'Auswahl'
		},
		options: 'Auswahlmöglichkeiten',
		optionsHint: 'Eine pro Zeile',
		required: 'Pflichtangabe',
		up: 'Nach oben',
		down: 'Nach unten',
		yesNo: (value) => (value === 'true' ? 'Ja' : 'Nein'),
		notRetroactive:
			'Vorhandene Dokumente bleiben, wie sie sind, bis jemand ihre Angaben ändert oder sie verschiebt.',
		exists: 'Einen Typ mit diesem Namen gibt es schon.',
		remove: 'Typ löschen',
		removeText: (name) => `Den Dokumenttyp „${name}“ löschen?`,
		inUse: 'Dieser Typ wird noch verwendet: von Dokumenten, von Ordnern oder im Aufbewahrungsplan.'
	},

	search: {
		title: 'Suche',
		text: 'Wörter im Dokument',
		hint: 'Findet Wörter im Titel, in den Angaben und im Inhalt, auch als Teil eines längeren Worts. In Anführungszeichen genau so, wie du sie schreibst.',
		submit: 'Suchen',
		type: 'Typ',
		status: 'Status',
		folder: 'Ordner',
		all: 'Alle',
		filed: 'Abgelegt',
		filter: 'Eingrenzen',
		range: { from: 'von', to: 'bis' },
		clear: 'Suche leeren',
		found: (n) => count(n, 'Dokument gefunden', 'Dokumente gefunden'),
		none: 'Nichts gefunden.',
		noneHint:
			'Versuche es mit weniger oder kürzeren Wörtern. Gescannte Seiten ohne Text findet die Suche nur über Titel und Angaben.',
		years: 'Nach Jahr eingrenzen',
		pages: 'Weitere Treffer',
		page: (n, of) => `Seite ${n} von ${of}`,
		previous: 'Vorige',
		next: 'Nächste'
	},

	users: {
		title: 'Benutzer und Gruppen',
		create: 'Benutzer anlegen',
		column: { name: 'Name', groups: 'Gruppen', account: 'Konto' },
		administrator: 'Verwaltet Strata',
		active: 'Aktiv',
		disabled: 'Gesperrt',
		service: 'Dienst',
		viaSso: 'über Firmenkonto',
		noSignIn: 'kann sich noch nicht anmelden',
		note: 'Wer Strata verwaltet, sieht fremde Dokumente nicht automatisch. Konten werden gesperrt statt gelöscht, damit der Verlauf nachvollziehbar bleibt.',
		editTitle: (name) => `${name} bearbeiten`,
		name: 'Benutzername',
		displayName: 'Name',
		password: 'Passwort',
		newPassword: 'Neues Passwort',
		newPasswordHint: 'Leer lassen, um es zu behalten. Ein neues meldet die Person überall ab.',
		administratorField: 'Verwaltet Strata',
		disabledField: 'Gesperrt: kann sich nicht anmelden und wird überall abgemeldet',
		ssoSubject: 'Kennung beim Anmeldedienst',
		ssoHint: 'Der Wert „sub“ der Person, um ein bestehendes Konto zu verknüpfen.',
		exists: 'Dieser Name ist vergeben.',
		lastAdministrator: 'Mindestens ein aktives Konto muss Strata verwalten.',
		groups: 'Gruppen',
		createGroup: 'Gruppe anlegen',
		groupName: 'Name der Gruppe',
		members: (n) => (n === 0 ? 'Niemand' : count(n, 'Person', 'Personen')),
		membersOf: (name) => `Mitglieder von ${name}`,
		fromSso: 'über Firmenkonto',
		removeGroup: 'Gruppe löschen',
		groupInUse: 'Diese Gruppe hat noch irgendwo Zugriff. Entferne sie dort zuerst.',
		noGroups: 'Noch keine Gruppen. Mit Gruppen gibst du mehreren Personen auf einmal Zugriff.'
	},

	account: {
		title: 'Dein Konto',
		signedInAs: (name) => `Angemeldet als ${name}`,
		language: 'Sprache',
		password: 'Passwort ändern',
		current: 'Aktuelles Passwort',
		next: 'Neues Passwort',
		submit: 'Passwort ändern',
		note: 'Das meldet dich auf allen anderen Geräten ab und entfernt deine API-Token.',
		done: 'Passwort geändert.',
		wrong: 'Das aktuelle Passwort ist falsch.'
	}
};
