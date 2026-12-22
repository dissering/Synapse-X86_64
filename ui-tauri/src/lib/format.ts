import type { ScriptErrorKind } from '../types/backend';

const pad = (value: number) => value.toString().padStart(2, '0');

export function localTimestamp(iso: string): string {
	const date = new Date(iso);
	if (Number.isNaN(date.getTime())) return '';
	return `${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
}

export const ERROR_KIND_LABELS: Record<ScriptErrorKind, string> = {
	syntax: 'Syntax Error',
	runtime: 'Runtime Error',
	timeout: 'Execution Timed Out',
	environment: 'Environment Error',
	internal: 'Internal Executor Error'
};

export function levelKind(level: number): 'output' | 'warning' | 'error' {
	if (level === 1) return 'warning';
	if (level === 2) return 'error';
	return 'output';
}

export function randomTitle(length = 12): string {
	const chars = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz';
	let text = '';
	for (let index = 0; index < length; index += 1) {
		text += chars[Math.floor(Math.random() * chars.length)];
	}
	return text;
}
