import type { AccessList, Identity, Level, Trustee } from './api';

export interface Grant {
	kind: 'anyone' | 'user' | 'group';
	name: string;
	level: Level;
}

/** From the least to the most; each includes the ones before. */
export const LEVELS: Level[] = ['view', 'edit', 'manage'];

function describe(trustee: Trustee): Omit<Grant, 'level'> {
	if (trustee === 'anyone') return { kind: 'anyone', name: '' };
	return 'user' in trustee
		? { kind: 'user', name: trustee.user }
		: { kind: 'group', name: trustee.group };
}

export function grantKey(grant: Omit<Grant, 'level'>): string {
	return `${grant.kind}:${grant.name}`;
}

/** An access list as one row per person or group, with their highest level. */
export function toGrants(list: AccessList): Grant[] {
	const grants = new Map<string, Grant>();
	for (const level of [...LEVELS].reverse()) {
		for (const trustee of list[level]) {
			const grant = { ...describe(trustee), level };
			if (!grants.has(grantKey(grant))) grants.set(grantKey(grant), grant);
		}
	}
	return [...grants.values()];
}

export function toAccessList(grants: Grant[]): AccessList {
	const list: AccessList = { view: [], edit: [], manage: [] };
	for (const { kind, name, level } of grants) {
		list[level].push(
			kind === 'anyone' ? 'anyone' : kind === 'user' ? { user: name } : { group: name }
		);
	}
	return list;
}

export function mayManage(grants: Grant[], me: Identity): boolean {
	return grants.some(
		({ kind, name, level }) =>
			level === 'manage' &&
			(kind === 'anyone' ||
				(kind === 'user' && name === me.user) ||
				(kind === 'group' && me.groups.includes(name)))
	);
}
