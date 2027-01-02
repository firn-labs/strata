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
		intro:
			'Lege das erste Konto an. Es verwaltet Benutzer, Gruppen und Ordner. Die Sprache kannst du unten wechseln.',
		code: 'Einrichtungscode',
		codeHint:
			'Steht im Protokoll des Servers, in der Zeile „Setup code“, falls nicht einer in der Konfiguration festgelegt wurde.',
		name: 'Benutzername',
		nameHint: 'Kleinbuchstaben, Ziffern und . _ - @. Lässt sich später nicht ändern.',
		displayName: 'Dein Name',
		password: 'Passwort',
		passwordHint: 'Mindestens 12 Zeichen',
		submit: 'Konto anlegen',
		wrongCode:
			'Dieser Einrichtungscode ist falsch. Falls keiner festgelegt wurde, gibt es bei jedem Start des Servers einen neuen.',
		alreadyDone: 'Strata ist schon eingerichtet. Melde dich stattdessen an.',
		progress: (step, steps) => `Schritt ${step} von ${steps}`,
		next: 'Speichern und weiter',
		skip: 'Überspringen',
		finish: 'Strata öffnen',
		steps: {
			people: {
				title: 'Wer arbeitet mit?',
				intro:
					'Mit Gruppen musst du später nicht alle einzeln nennen. Das geht auch zu einem späteren Zeitpunkt.'
			},
			folder: {
				title: 'Dein erster Ordner',
				intro: 'Dokumente liegen in Ordnern, und Ordner bestimmen, wer sie sieht.'
			},
			types: {
				title: 'Was legt ihr ab?',
				intro:
					'Ein Dokumenttyp bestimmt, welche Angaben zu einem Dokument gehören. Danach kannst du suchen. Alles lässt sich später ändern.'
			},
			done: { title: 'Strata ist bereit', intro: 'Drei Dinge für alle, die es betreiben:' }
		},
		afterwards: [
			'Bewahre eine Kopie des Betreiberschlüssels außerhalb dieses Rechners auf. Ohne ihn sind verschlüsselte Dokumente verloren, auch mit einer Sicherung.',
			'Richte regelmäßige Sicherungen ein. Vorher wird nichts gesichert. Die Seite „Betrieb“ zeigt den Stand.',
			'Bevor andere Strata über das Netz nutzen, muss HTTPS davor.'
		],
		group: 'Name einer Gruppe',
		groupHint: 'Zum Beispiel ein Team oder eine Abteilung',
		withMe: 'Ich gehöre auch dazu',
		person: (n) => `Person ${n}`,
		theirName: 'Name',
		theirPassword: 'Erstes Passwort',
		theirPasswordHint:
			'Mindestens 12 Zeichen. Gib es persönlich weiter; nach dem Anmelden lässt es sich ändern.',
		addPerson: 'Person hinzufügen',
		removePerson: (n) => `Person ${n} entfernen`,
		nameTaken: 'Diesen Namen gibt es schon. Wähle einen anderen.',
		folderExample: 'Rechnungen',
		foldersExist: (names) => `Es gibt schon: ${names}`,
		whoWorks: 'Wer legt dort Dokumente ab?',
		onlyMe: 'Nur ich',
		whoHint: 'Du verwaltest den Ordner in jedem Fall.',
		whichTypes: 'Mit diesen Typen anfangen',
		typesExist: (names) => `Es gibt schon: ${names}`,
		templates: {
			invoice: {
				name: 'Rechnung',
				fields: {
					supplier: 'Lieferant',
					number: 'Rechnungsnummer',
					date: 'Rechnungsdatum',
					amount: 'Betrag',
					due: 'Fällig am'
				}
			},
			contract: {
				name: 'Vertrag',
				fields: {
					partner: 'Vertragspartner',
					start: 'Beginn',
					end: 'Ende',
					notice: 'Kündigungsfrist'
				}
			},
			letter: {
				name: 'Brief',
				fields: { sender: 'Absender', date: 'Datum', reference: 'Zeichen' }
			}
		}
	},

	nav: {
		folders: 'Ordner',
		open: 'Menü anzeigen',
		close: 'Menü ausblenden',
		unfiled: 'Ohne Ordner',
		types: 'Dokumenttypen',
		search: 'Suche',
		users: 'Benutzer und Gruppen',
		account: 'Dein Konto',
		tasks: 'Deine Aufgaben',
		notifications: 'Mitteilungen',
		flows: 'Abläufe',
		connections: 'Verbindungen',
		operations: 'Betrieb',
		expand: (name) => `Ordner in ${name} anzeigen`,
		collapse: (name) => `Ordner in ${name} ausblenden`,
		skip: 'Zum Inhalt springen'
	},

	start: {
		title: 'Noch keine Ordner',
		admin: 'Dokumente liegen in Ordnern, und Ordner bestimmen, wer sie sieht. Lege den ersten an.',
		guide: 'Geführte Einrichtung fortsetzen',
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
		export: 'Ordner exportieren',
		exporting: 'Der Export wird heruntergeladen. Er enthält, was du in diesem Ordner sehen darfst.',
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
			empty: 'Nicht möglich: Die Datei enthält keinen Text, oder er ließ sich nicht erkennen',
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
		startFlow: 'Ablauf starten',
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
			'Versuche es mit weniger oder kürzeren Wörtern. Was sich auf Scans und Fotos nicht erkennen ließ, findet die Suche nur über Titel und Angaben.',
		years: 'Nach Jahr eingrenzen',
		pages: 'Weitere Treffer',
		page: (n, of) => `Seite ${n} von ${of}`,
		previous: 'Vorige',
		next: 'Nächste'
	},

	flows: {
		title: 'Abläufe',
		intro:
			'Ein Ablauf erledigt von selbst, was du sonst von Hand tust: zum Beispiel eine Freigabe einholen und das Dokument danach ablegen.',
		none: 'Es gibt noch keine Abläufe, die du benutzen darfst.',
		create: 'Neuer Ablauf',
		import: 'Abläufe importieren',
		exportAll: 'Alle exportieren',
		column: { name: 'Ablauf', state: 'Zustand', rights: 'Nutzt die Rechte von' },
		on: 'Ein',
		off: 'Aus',
		needsWork: 'Muss korrigiert werden',
		didNotStart: 'Nicht gestartet',
		nobody: 'niemandem',
		templates: {
			title: 'Was soll der Ablauf tun?',
			empty: { name: 'Etwas Eigenes', text: 'Beginne mit einem leeren Ablauf.' },
			approval: {
				name: 'Große Beträge freigeben lassen',
				text: 'Holt eine Freigabe ein, wenn ein Betrag über einer Grenze liegt, und verschiebt das Dokument dann.',
				instructions: 'Dürfen wir das bezahlen?',
				rejected: 'Eine Rechnung wurde nicht freigegeben.'
			},
			review: {
				name: 'Ein Dokument prüfen lassen',
				text: 'Du startest ihn selbst. Jemand gibt das Dokument frei, danach wird es archiviert.',
				instructions: 'Ist das so richtig?',
				rejected: 'Ein Dokument wurde nicht freigegeben.'
			},
			inbox: {
				name: 'Neues im Ordner melden',
				text: 'Sagt einer Gruppe Bescheid, wenn in einem Ordner ein Dokument dazukommt.',
				message: 'Es gibt ein neues Dokument.'
			},
			reminder: {
				name: 'Regelmäßig erinnern',
				text: 'Sagt Leuten etwas, zum Beispiel jeden Montag.',
				message: 'Bitte sieh den Eingang durch.'
			}
		},
		editor: {
			newTitle: 'Neuer Ablauf',
			name: 'Name des Ablaufs',
			save: 'Speichern',
			saved: 'Ablauf gespeichert.',
			unsaved: 'Noch nicht gespeichert',
			leave: 'Deine Änderungen am Ablauf sind nicht gespeichert. Trotzdem verlassen?',
			turnOn: 'Einschalten',
			turnOff: 'Ausschalten',
			saveAndTurnOn: 'Speichern und einschalten',
			turnedOn: 'Der Ablauf ist eingeschaltet.',
			turnedOff: 'Der Ablauf ist aus. Was schon läuft, läuft weiter.',
			start: 'Jetzt starten',
			runs: 'Durchläufe',
			access: 'Zugriff',
			export: 'Exportieren',
			remove: 'Ablauf löschen',
			removeText: (name) => `Den Ablauf „${name}“ löschen? Was davon noch läuft, wird abgebrochen.`,
			view: 'Ansicht',
			picture: 'Bild',
			list: 'Liste',
			readOnly: 'Du darfst diesen Ablauf starten, aber nicht ändern.',
			rights: (name) =>
				`Der Ablauf nutzt die Rechte von ${name}. Wenn du änderst, was er tut, nutzt er ab dann deine.`,
			rightsOwn: 'Der Ablauf nutzt deine Rechte.',
			rightsNew: 'Der Ablauf wird deine Rechte nutzen. Er kann nichts, was du nicht selbst darfst.',
			rightsNobody: 'Für diesen Ablauf ist niemand verantwortlich, deshalb kann er nichts tun.',
			takeOver: 'Meine Rechte nutzen',
			takenOver: 'Der Ablauf nutzt jetzt deine Rechte.',
			problems: (n) => (n === 1 ? 'Eine Sache fehlt noch' : `${n} Sachen fehlen noch`),
			hints: 'Sieh dir das noch an',
			triggerProblem: (time) => `Am ${time} ist der Ablauf nicht gestartet:`,
			conflict: 'Inzwischen hat jemand anders gespeichert',
			conflictText: (name) =>
				`${name} hat diesen Ablauf gespeichert, während du ihn offen hattest. Du kannst dir diese Fassung ansehen, dann sind deine Änderungen weg. Oder du speicherst deine als neueste.`,
			conflictLoad: 'Andere Fassung ansehen',
			conflictSave: 'Meine trotzdem speichern',
			zoomIn: 'Vergrößern',
			zoomOut: 'Verkleinern',
			fit: 'Alles zeigen',
			zoom: 'Größe des Bilds'
		},
		node: {
			settings: 'Einstellungen',
			remove: 'Schritt entfernen',
			next: 'Wie geht es weiter?',
			nothing: 'Gar nicht, dieser Weg endet hier.',
			add: 'Schritt hinzufügen',
			addAfter: (title, exit) =>
				exit
					? `Schritt nach „${title}“ hinzufügen, wenn ${exit}`
					: `Schritt nach „${title}“ hinzufügen`,
			addTitle: 'Was soll als Nächstes passieren?',
			addStart: 'Weiteren Start hinzufügen',
			existing: 'Oder weiter mit einem Schritt, den es schon gibt',
			cut: (title) => `Nicht mit „${title}“ weitermachen`,
			goTo: (title) => `„${title}“ zeigen`,
			incomplete: 'unvollständig'
		},
		exit: { true: 'Ja', false: 'Nein', approved: 'Freigegeben', rejected: 'Abgelehnt' },
		kinds: {
			approval: { name: 'Freigabe einholen', text: 'Jemand gibt frei oder lehnt ab.' },
			condition: { name: 'Etwas prüfen', text: 'Je nach Antwort geht es anders weiter.' },
			move: { name: 'Verschieben', text: 'Legt das Dokument in einen anderen Ordner.' },
			set_metadata: { name: 'Angaben eintragen', text: 'Setzt oder leert Angaben des Dokuments.' },
			change_status: { name: 'Status ändern', text: 'Zum Beispiel auf „Archiviert“.' },
			notify: { name: 'Bescheid sagen', text: 'Schickt Personen oder Gruppen eine Mitteilung.' },
			call: { name: 'Anderes System fragen', text: 'Ruft ein System auf, das verbunden ist.' }
		},
		trigger: {
			question: 'Wann geht es los?',
			manual: 'Wenn jemand ihn startet',
			filed: 'Wenn ein Dokument abgelegt wird',
			status_changed: 'Wenn sich der Status ändert',
			schedule: 'Zu bestimmten Zeiten',
			manualHint: 'Das können alle, die den Ablauf starten dürfen, hier oder bei einem Dokument.',
			filedHint:
				'Entwürfe anderer starten ihn nicht, weil die sonst noch niemand sehen kann. Um auch die zu erfassen, wähle „Wenn sich der Status ändert“ auf „In Gebrauch“.',
			folder: 'In welchem Ordner?',
			anyFolder: 'Egal in welchem',
			subfolders: 'Auch in den Ordnern darin',
			type: 'Welcher Typ?',
			anyType: 'Egal welcher',
			from: 'Von',
			to: 'Auf',
			anyStatus: 'Egal welcher',
			at: 'Uhrzeit',
			days: 'An welchen Tagen?',
			daily: 'Jeden Tag',
			weekly: 'An bestimmten Wochentagen',
			monthly: 'An bestimmten Tagen im Monat',
			monthlyHint: 'In kürzeren Monaten zählt der letzte Tag.',
			zone: 'Zeitzone',
			about: 'Worum geht es?',
			once: 'Um kein Dokument, er läuft nur einmal',
			each: 'Um jedes Dokument in einem Ordner',
			filter: 'Nur die, auf die dieser Filter passt',
			filterHint: 'Geschrieben wie in der Such-Schnittstelle, zum Beispiel status:draft'
		},
		weekdays: {
			monday: 'Montag',
			tuesday: 'Dienstag',
			wednesday: 'Mittwoch',
			thursday: 'Donnerstag',
			friday: 'Freitag',
			saturday: 'Samstag',
			sunday: 'Sonntag'
		},
		words: {
			in: (folder) => `in ${folder}`,
			anywhere: 'egal in welchem Ordner',
			into: (folder) => `nach ${folder}`,
			become: (status) => `auf „${status}“`,
			was: (status) => `von „${status}“`,
			at: (days, time) => `${days}, ${time} Uhr`,
			monthDays: (days) => `am ${days.join('., ')}. des Monats`,
			each: (folder) => `für jedes Dokument in ${folder}`,
			cleared: 'leer',
			or: (names) =>
				names.length < 2 ? names.join('') : `${names.slice(0, -1).join(', ')} oder ${names.at(-1)}`,
			and: (names) =>
				names.length < 2 ? names.join('') : `${names.slice(0, -1).join(', ')} und ${names.at(-1)}`,
			by: (names) => `von ${names}`,
			within: (days) => (days === 1 ? 'innerhalb eines Tages' : `innerhalb von ${days} Tagen`),
			open: 'noch offen'
		},
		folder: 'Ordner',
		choose: 'Bitte wählen',
		gone: (name) => `${name} (nicht verfügbar)`,
		people: {
			who: 'Wem?',
			assignees: 'Wer entscheidet?',
			assigneesHint:
				'Die erste Antwort zählt. Zugriff auf das Dokument müssen sie selbst haben, den bekommen sie hierdurch nicht.',
			add: 'Person oder Gruppe hinzufügen',
			none: 'Noch niemand'
		},
		approval: {
			instructions: 'Was sollen sie entscheiden?',
			due: 'Wie viele Tage haben sie Zeit?',
			dueHint: 'Leer lassen, wenn es nicht eilt.',
			escalate: 'Wer darf danach auch entscheiden?'
		},
		details: {
			intro: 'Andere Angaben bleiben, wie sie sind.',
			detail: 'Angabe',
			value: 'Neuer Wert',
			clear: 'Diese Angabe leeren',
			add: 'Weitere Angabe',
			other: 'Andere Angabe …',
			otherName: 'Ihr Name',
			insert: 'Wert einsetzen',
			insertHint: 'Die Lücke wird gefüllt, wenn der Ablauf läuft.'
		},
		status: { to: 'Neuer Status', comment: 'Kommentar für den Verlauf' },
		notify: {
			text: 'Text',
			hint: 'Wer das Dokument sehen darf, bekommt es verlinkt. Schreib hier nichts hinein, was nicht alle davon wissen sollen.'
		},
		call: {
			connection: 'System',
			none: 'Es gibt keine Verbindung, die du nutzen darfst. Wer Strata verwaltet, kann eine einrichten.',
			method: 'Was soll es tun?',
			methods: {
				get: 'Etwas nachsehen (GET)',
				post: 'Etwas senden (POST)',
				put: 'Etwas ersetzen (PUT)',
				patch: 'Etwas ändern (PATCH)',
				delete: 'Etwas löschen (DELETE)'
			},
			path: 'Adresse innerhalb des Systems',
			pathHint: (url) => `Kommt hinter ${url}`,
			body: 'Was gesendet wird',
			bodyHint: 'Mit den Namen, die das andere System erwartet.',
			bodyOther:
				'Dieser Inhalt ist zu verschachtelt, um ihn hier zu bearbeiten. Er bleibt, wie er ist.',
			key: 'Name',
			value: 'Wert',
			add: 'Wert hinzufügen',
			save: 'Aus der Antwort merken',
			saveHint:
				'Gemerkte Werte lassen sich in späteren Schritten nutzen. Die Stelle schreibst du wie terms.0.limit: Namen und Positionen, mit Punkten getrennt.',
			saveName: 'Merken als',
			savePlace: 'Stelle in der Antwort',
			addSave: 'Wert merken'
		},
		condition: {
			field: 'Was wird geprüft?',
			basics: 'Dokument',
			kept: 'Gemerkte Werte',
			operator: 'Wie?',
			value: 'Womit?',
			missing:
				'Fehlt diese Angabe im Dokument, hält der Ablauf an. Wenn das vorkommen kann, prüfe vorher, ob sie „ausgefüllt ist“.',
			operators: {
				equals: 'ist',
				not_equals: 'ist nicht',
				greater_than: 'ist größer als',
				at_least: 'ist mindestens',
				less_than: 'ist kleiner als',
				at_most: 'ist höchstens',
				exists: 'ist ausgefüllt'
			},
			dates: {
				equals: 'ist am',
				not_equals: 'ist nicht am',
				greater_than: 'ist nach dem',
				at_least: 'ist am oder nach dem',
				less_than: 'ist vor dem',
				at_most: 'ist am oder vor dem',
				exists: 'ist ausgefüllt'
			}
		},
		fields: {
			title: 'Titel',
			owner: 'Besitzer',
			doc_type: 'Typ',
			team: 'Team',
			folder: 'Ordner',
			status: 'Status',
			document: 'Kennung des Dokuments'
		},
		keptValue: (name) => `Gemerkter Wert „${name}“`,
		problem: {
			name: 'Der Ablauf braucht einen Namen.',
			noTrigger: 'Der Ablauf braucht einen Start.',
			time: 'Wähle eine Uhrzeit.',
			folder: 'Wähle einen Ordner.',
			values: 'Wähle, welche Angaben eingetragen werden.',
			people: 'Wähle mindestens eine Person oder Gruppe.',
			text: 'Schreib, was du mitteilen willst.',
			connection: 'Wähle ein System.',
			path: 'Die Adresse muss mit „/“ beginnen.',
			keep: 'Um einen Wert zu merken, braucht er einen Namen aus Buchstaben und Ziffern und seine Stelle in der Antwort.',
			keyless: 'Jeder Wert braucht einen Namen.',
			field: 'Wähle, was geprüft wird.',
			value: 'Gib an, womit verglichen wird.',
			comparable: 'Größer oder kleiner können nur Zahlen und Daten sein.',
			gap: 'Eine Lücke in doppelten geschweiften Klammern hat einen Namen, den es nicht gibt.',
			unknownFolder: 'Diesen Ordner gibt es nicht, oder du hast keinen Zugriff darauf.',
			unknownType: 'Diesen Dokumenttyp gibt es nicht mehr.',
			unknownPerson: 'Jemand hiervon hat kein Konto mehr, oder die Gruppe gibt es nicht mehr.',
			unreachable: 'Hierher führt kein Weg, also passiert das nie.',
			noStep: 'Nach diesem Start passiert noch nichts.',
			noDocument:
				'Bei diesem Start geht es um kein Dokument, ein späterer Schritt braucht aber eins.'
		},
		startDialog: {
			title: (name) => `„${name}“ starten`,
			pick: 'Ablauf starten',
			which: 'Welchen Ablauf?',
			none: 'Es gibt keinen Ablauf, den du von Hand starten könntest.',
			trigger: 'Wo soll er beginnen?',
			document: 'Für welches Dokument?',
			without: 'Ohne Dokument',
			search: 'Dokument suchen',
			searchHint: 'Wörter aus dem Titel oder dem Inhalt',
			noHits: 'Nichts gefunden.',
			action: 'Starten',
			started: 'Der Ablauf läuft.'
		},
		accessDialog: {
			title: (name) => `Zugriff auf „${name}“`,
			run: 'Wer darf ihn starten und seine Durchläufe sehen?',
			edit: 'Wer darf ihn auch ändern?',
			hint: 'Was ein Ablauf über ein Dokument verrät, sehen nur die, die das Dokument sehen dürfen.',
			losing: 'Damit kannst du den Ablauf selbst nicht mehr ändern.'
		},
		importDialog: {
			file: 'Exportierte Datei',
			conflict: 'Wenn es einen Ablauf schon gibt',
			fail: 'Nichts importieren',
			skip: 'Den vorhandenen behalten',
			replace: 'Den vorhandenen ersetzen',
			note: 'Importierte Abläufe sind aus, bis du sie dir angesehen hast.',
			unreadable: 'Das ist keine Datei mit exportierten Abläufen.',
			exists: 'Mindestens einen dieser Abläufe gibt es schon. Wähle, was mit ihm passieren soll.',
			done: (n) => (n === 1 ? 'Ein Ablauf importiert.' : `${n} Abläufe importiert.`)
		}
	},

	runs: {
		title: (name) => `Durchläufe von „${name}“`,
		none: 'Dieser Ablauf ist noch nie gelaufen.',
		noneLike: 'Solche Durchläufe gibt es nicht.',
		all: 'Alle',
		column: { started: 'Gestartet', by: 'Von', state: 'Zustand', steps: 'Schritte' },
		schedule: 'Zeitplan',
		older: 'Ältere Durchläufe',
		status: {
			running: 'Läuft',
			waiting: 'Wartet auf eine Entscheidung',
			completed: 'Fertig',
			failed: 'Angehalten',
			canceled: 'Abgebrochen'
		},
		runTitle: (time) => `Durchlauf vom ${time}`,
		back: 'Alle Durchläufe',
		document: 'Dokument',
		noDocument: 'Es geht um kein Dokument',
		withheld:
			'Du siehst, welche Schritte es gab, aber nicht das Dokument und was darüber bekannt ist, weil du es nicht ansehen darfst.',
		rights: 'Nutzt die Rechte von',
		steps: 'Was passiert ist',
		cancel: 'Durchlauf abbrechen',
		cancelText: 'Diesen Durchlauf anhalten? Was er schon getan hat, bleibt so.',
		next: 'Der nächste Schritt ist in Arbeit.',
		waiting: (names, n) =>
			n === 1
				? `Es geht weiter, sobald ${names} entscheidet.`
				: `Es geht weiter, sobald jemand davon entscheidet: ${names}.`,
		retry: (attempts, time) =>
			`Der nächste Schritt hat bisher ${attempts === 1 ? 'einmal' : `${attempts}-mal`} nicht geklappt. Um ${time} Uhr wird er noch einmal versucht.`,
		did: {
			triggered: 'Gestartet',
			executed: 'Erledigt',
			already: 'War schon so',
			answered: (status) => `Das andere System hat mit ${status} geantwortet`,
			approved: (name) => `Freigegeben von ${name}`,
			rejected: (name) => `Abgelehnt von ${name}`,
			failed: 'Das hat nicht geklappt',
			decided: (answer, field, value) => `${answer}: ${field} ist ${value}`,
			decidedMissing: (answer, field) => `${answer}: ${field} ist nicht ausgefüllt`
		},
		reasons: {
			missing: (field) =>
				`${field} ist nicht ausgefüllt. Ergänze die Angabe und starte den Ablauf noch einmal, oder lass ihn vorher prüfen, ob sie ausgefüllt ist.`,
			compare: (field) =>
				`${field} ist weder eine Zahl noch ein Datum, das sich vergleichen lässt.`,
			noDocument: 'Dieser Schritt braucht ein Dokument, aber in diesem Durchlauf geht es um keins.',
			gone: 'Das Dokument gibt es nicht mehr, oder die Person, deren Rechte der Ablauf nutzt, darf es nicht mehr sehen.',
			person:
				'Die Person, deren Rechte der Ablauf nutzt, hat kein aktives Konto mehr. Jemand anders muss den Ablauf übernehmen.',
			nobody: 'Für den Ablauf ist niemand verantwortlich.',
			unreachable: 'Der Server ist gerade nicht erreichbar.',
			other: (status) => `Das andere System hat abgelehnt und mit ${status} geantwortet.`,
			connection: 'Die Verbindung zum anderen System funktioniert gerade nicht.',
			details: 'Dem Dokument fehlen Angaben, die sein Typ oder der Ordner verlangt.',
			types: 'Der Ordner nimmt keine Dokumente dieses Typs.',
			server: (text) => `Der Server sagt: ${text}`
		}
	},

	tasks: {
		title: 'Deine Aufgaben',
		none: 'Niemand wartet auf dich.',
		noneHint: 'Hier findest du, was Abläufe dich entscheiden lassen.',
		due: (date) => `Bis ${date}`,
		overdue: (date) => `Überfällig seit ${date}`,
		since: (date) => `Seit ${date}`,
		question: 'Freigabe',
		from: (flow) => `Gefragt vom Ablauf „${flow}“`,
		comment: 'Kommentar',
		commentHint: 'Lesen können ihn alle, die diesen Durchlauf und das Dokument sehen dürfen.',
		approve: 'Freigeben',
		reject: 'Ablehnen',
		approved: 'Du hast freigegeben.',
		rejected: 'Du hast abgelehnt.',
		tooLate: 'Jemand anders war schneller, oder der Durchlauf wurde abgebrochen.',
		closed: {
			approved: (name, time) => `${name} hat am ${time} freigegeben.`,
			rejected: (name, time) => `${name} hat am ${time} abgelehnt.`,
			canceled: 'Der Durchlauf wurde abgebrochen, es gibt nichts mehr zu entscheiden.'
		},
		noDocument: 'Hier geht es um kein Dokument.',
		noAccess:
			'Du darfst das Dokument nicht ansehen. Bitte jemanden, der den Ordner verwaltet, um Zugriff, bevor du entscheidest.',
		toDocument: 'Dokument öffnen',
		count: (n) => count(n, 'Aufgabe', 'Aufgaben')
	},

	notifications: {
		title: 'Mitteilungen',
		none: 'Es gibt nichts Neues.',
		readAll: 'Alle als gelesen markieren',
		unread: 'Neu',
		count: (n) => `${n} neu`,
		older: 'Ältere',
		kind: {
			message: (subject) => subject,
			task: (subject) => `Deine Entscheidung ist gefragt: ${subject}`,
			task_overdue: (subject) => `Deine Entscheidung ist überfällig: ${subject}`,
			task_escalated: (subject) => `Überfällig, und jetzt darfst auch du entscheiden: ${subject}`,
			retention: (subject) => `Eine Aufbewahrungsfrist endet: ${subject}`
		},
		toTask: 'Entscheiden',
		hidden: 'Zu einem Dokument, das du nicht ansehen darfst'
	},

	operations: {
		title: 'Betrieb',
		refresh: 'Aktualisieren',
		attention: 'Darum sollte sich jemand kümmern',
		allWell: 'Alles läuft, und es gibt eine aktuelle Sicherung.',
		concerns: {
			storageUnavailable:
				'Der Speicher für Dateien antwortet nicht. Dokumente lassen sich nicht öffnen.',
			backupsUnreadable: 'Das Verzeichnis für Sicherungen lässt sich nicht lesen.',
			backupFailed: 'Die letzte geplante Sicherung ist fehlgeschlagen.',
			noBackup: 'Es gibt noch keine Sicherung. Mach jetzt eine; wie, steht in docs/operations.md.',
			backupOld: 'Die letzte Sicherung ist zu alt.',
			backupIncomplete:
				'Die letzte Sicherung ist unvollständig, weil gespeicherte Dateien fehlen oder beschädigt sind. „verify“ nennt sie.',
			storageFull: 'Es ist nur noch wenig Platz frei.',
			engineMissing: 'Der Dienst für Abläufe antwortet nicht. Abläufe stehen still.',
			versionsDiffer:
				'Server und Dienst für Abläufe haben verschiedene Versionen. Aktualisiere beide.',
			textsFailed: 'Einige Dokumente konnten für die Suche nicht gelesen werden.',
			mailsFailed: 'E-Mails konnten nicht verschickt werden.',
			retentionExpired:
				'Bei einigen Dokumenten ist die Aufbewahrungsfrist vorbei. Die Zuständigen wissen Bescheid.'
		},
		backups: 'Sicherung',
		lastBackup: 'Letzte Sicherung',
		never: 'Noch keine',
		documents: (n) => count(n, 'Dokument', 'Dokumente'),
		failure: 'Letzter Fehlschlag',
		schedule: 'Zeitplan',
		daily: (at, zone) => `Jeden Tag um ${at} Uhr (${zone})`,
		keep: (n) => `Die neuesten ${n} bleiben erhalten.`,
		noSchedule: 'Keine automatische Sicherung',
		noScheduleHint: 'Dafür setzt der Betreiber STRATA_BACKUP_AT.',
		stored: 'Vorhandene Sicherungen',
		keyHint:
			'Der Betreiberschlüssel ist nicht Teil einer Sicherung. Ohne ihn lassen sich verschlüsselte Dokumente nicht wiederherstellen: Bewahre eine Kopie an einem anderen Ort auf.',
		work: 'Im Hintergrund',
		texts: 'Texte für die Suche lesen',
		mails: 'E-Mails',
		retention: 'Aufbewahrungsfristen',
		workState: (waiting, failed) =>
			waiting || failed ? `${waiting} offen, ${failed} fehlgeschlagen` : 'Nichts offen',
		noRecognition: 'Scans werden nicht gelesen: Die Texterkennung ist nicht eingerichtet.',
		noMails: 'Es ist kein Mailserver eingerichtet.',
		expired: (n) => (n ? `${count(n, 'Dokument', 'Dokumente')} über der Frist` : 'Nichts fällig'),
		retentionHint:
			'Strata prüft das jede Stunde und sagt den Zuständigen Bescheid. Von selbst löscht es nichts.',
		retryTexts: 'Fehlgeschlagene Dokumente neu lesen',
		retryMails: 'Fehlgeschlagene E-Mails neu senden',
		retrying: 'Das läuft jetzt im Hintergrund.',
		textless: 'Dokumente ohne durchsuchbaren Text',
		textlessHint: 'Sie werden nur über Titel und Angaben gefunden, nicht über ihren Inhalt.',
		document: 'Dokument',
		reason: 'Warum',
		reasons: {
			failed: 'Ließ sich nicht lesen',
			empty: 'Enthält keinen erkennbaren Text',
			unsupported: 'Dateiformat ist nicht lesbar'
		},
		others: (n) =>
			n === 1
				? 'Ein weiteres steht hier nicht, zum Beispiel, weil du keinen Zugriff hast.'
				: `${n} weitere stehen hier nicht, zum Beispiel, weil du keinen Zugriff hast.`,
		storage: 'Speicher',
		documentCount: 'Dokumente',
		files: (name) => `Dateien (${name})`,
		used: (files, size) => `${files} Dateien, ${size}`,
		free: (size) => `${size} frei`,
		unavailable: 'Antwortet nicht',
		database: 'Datenbank',
		version: 'Version',
		server: 'Server',
		engine: 'Dienst für Abläufe',
		noEngine: 'Antwortet nicht',
		upgradeHint: 'Mach vor einem Upgrade eine Sicherung. Die Schritte stehen in docs/operations.md.'
	},

	connections: {
		title: 'Verbindungen',
		intro:
			'Abläufe können nur Systeme aufrufen, die hier eingerichtet sind. Womit Strata sich dort ausweist, wird verschlüsselt aufbewahrt, nur an diese Adresse gesendet und nie wieder angezeigt.',
		none: 'Es gibt noch keine Verbindungen.',
		create: 'Verbindung einrichten',
		editTitle: (name) => `${name} bearbeiten`,
		name: 'Name',
		nameHint: 'Kleinbuchstaben ohne Umlaute, Ziffern, _ und -. Lässt sich später nicht ändern.',
		url: 'Adresse',
		urlHint: 'Zum Beispiel https://erp.example.org/api',
		private: 'Liegt im internen Netz',
		privateHint:
			'Erlaubt auch unverschlüsselte Adressen. Nur für Systeme, denen du vertraust: Abläufe erreichen damit das Netz, in dem Strata steht.',
		access: 'Wessen Abläufe dürfen sie nutzen?',
		secrets: 'Geheimnisse',
		secretsHint: 'Werden als Header mitgeschickt, zum Beispiel Authorization mit „Bearer …“.',
		header: 'Header',
		value: 'Wert',
		stored: 'hinterlegt',
		addSecret: 'Geheimnis hinzufügen',
		moved:
			'Die Adresse führt jetzt zu einem anderen System. Gib die Geheimnisse zur Sicherheit noch einmal ein.',
		remove: 'Verbindung entfernen',
		removeText: (name) =>
			`„${name}“ entfernen? Abläufe, die sie nutzen, halten an dieser Stelle an.`,
		exists: 'Eine Verbindung mit diesem Namen gibt es schon.',
		column: { name: 'Name', url: 'Adresse', access: 'Für Abläufe von' }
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
		email: 'E-Mail',
		emailHint: 'Für Mitteilungen, wenn ein Mailserver eingerichtet ist.',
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
