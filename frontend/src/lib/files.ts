/** What we know about files: types, names, and how to show them. */

const TYPES: Record<string, string> = {
	csv: 'text/csv',
	doc: 'application/msword',
	docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
	eml: 'message/rfc822',
	gif: 'image/gif',
	html: 'text/html',
	jpg: 'image/jpeg',
	json: 'application/json',
	md: 'text/markdown',
	msg: 'application/vnd.ms-outlook',
	odp: 'application/vnd.oasis.opendocument.presentation',
	ods: 'application/vnd.oasis.opendocument.spreadsheet',
	odt: 'application/vnd.oasis.opendocument.text',
	pdf: 'application/pdf',
	png: 'image/png',
	ppt: 'application/vnd.ms-powerpoint',
	pptx: 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
	svg: 'image/svg+xml',
	tif: 'image/tiff',
	txt: 'text/plain',
	log: 'text/plain',
	webp: 'image/webp',
	xls: 'application/vnd.ms-excel',
	xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
	xml: 'application/xml',
	yaml: 'application/yaml',
	yml: 'application/yaml',
	zip: 'application/zip'
};

const UNKNOWN = 'application/octet-stream';

function essence(contentType: string): string {
	return contentType.split(';')[0].trim().toLowerCase();
}

/** Browsers do not know every type, e.g. Markdown. */
export function contentTypeOf(file: { name: string; type: string }): string {
	const extension = file.name.split('.').pop()?.toLowerCase() ?? '';
	return file.type || TYPES[extension] || UNKNOWN;
}

/** `pdf` for `application/pdf`; empty for types without a usual ending. */
export function extensionOf(contentType: string): string {
	const type = essence(contentType);
	if (type === 'text/xml') return 'xml';
	return Object.keys(TYPES).find((extension) => TYPES[extension] === type) ?? '';
}

/** `scan_2026-12.pdf` → `scan_2026-12` */
export function titleFrom(fileName: string): string {
	return fileName.replace(/(.)\.[^.\s]{1,8}$/, '$1');
}

/** A name to download the document under. */
export function downloadName(title: string, contentType: string): string {
	// eslint-disable-next-line no-control-regex
	const name = title.replace(/[\u0000-\u001f<>:"/\\|?*]+/g, ' ').trim() || 'document';
	const extension = extensionOf(contentType);
	return !extension || name.toLowerCase().endsWith(`.${extension}`) ? name : `${name}.${extension}`;
}

export type PreviewKind = 'pdf' | 'image' | 'text' | 'none';

const IMAGES = ['png', 'jpeg', 'gif', 'webp', 'avif', 'bmp', 'svg+xml'].map((t) => `image/${t}`);
const TEXTS = ['json', 'xml', 'yaml', 'javascript', 'toml'].map((t) => `application/${t}`);

export function previewKind(contentType: string): PreviewKind {
	const type = essence(contentType);
	if (type === 'application/pdf') return 'pdf';
	if (IMAGES.includes(type)) return 'image';
	return type.startsWith('text/') || TEXTS.includes(type) ? 'text' : 'none';
}

export function formatSize(bytes: number, locale: string): string {
	const units = ['byte', 'kilobyte', 'megabyte', 'gigabyte'];
	let unit = 0;
	while (bytes >= 1000 && unit < units.length - 1) {
		bytes /= 1000;
		unit++;
	}
	return new Intl.NumberFormat(locale, {
		style: 'unit',
		unit: units[unit],
		unitDisplay: unit === 0 ? 'long' : 'short',
		maximumFractionDigits: bytes < 10 && unit > 0 ? 1 : 0
	}).format(bytes);
}
