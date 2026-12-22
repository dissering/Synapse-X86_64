import type { ConsoleEntry } from '../../types/backend';
import { ERROR_KIND_LABELS, localTimestamp } from '../format';

export interface LogRow {
	stamp: string;
	text: string;
	kind: 'output' | 'warning' | 'error';
	icon: boolean;
	trace: boolean;
	indent: number;
	bold: boolean;
}

function normalize(text: string): string {
	return text.replace(/\r\n/g, '\n').replace(/\r/g, '\n').replace(/\n+$/, '');
}

/** The logical lines ConsoleLogCanvas builds in AppendEntry. */
export function rowsFor(entry: ConsoleEntry): LogRow[] {
	const stamp = localTimestamp(entry.timestampUtc);
	if (entry.errorReport) {
		const report = entry.errorReport;
		const message = normalize(report.message ?? '');
		const messageLines = message.split('\n');
		let first = ERROR_KIND_LABELS[report.kind];
		if (report.source.trim()) first += ` (${report.source.trim()})`;
		if (messageLines.length > 0 && messageLines[0].length > 0) {
			first += `: ${messageLines[0]}`;
		}
		const rows: LogRow[] = [
			{ stamp, text: first, kind: 'error', icon: true, trace: false, indent: 0, bold: true }
		];
		for (let index = 1; index < messageLines.length; index += 1) {
			rows.push({
				stamp: '',
				text: messageLines[index],
				kind: 'error',
				icon: false,
				trace: false,
				indent: 3,
				bold: false
			});
		}
		if (report.traceback.trim() && report.traceback.trim() !== (report.message ?? '').trim()) {
			for (const line of normalize(report.traceback).split('\n')) {
				if (!line.length) continue;
				rows.push({
					stamp: '',
					text: line,
					kind: 'error',
					icon: false,
					trace: true,
					indent: 5,
					bold: false
				});
			}
		}
		return rows;
	}
	const body = normalize(entry.text ?? '');
	const bodyLines = body.split('\n');
	return bodyLines.map((line, index) => ({
		stamp: index === 0 ? stamp : '',
		text: line.replace(/\t/g, '    '),
		kind: entry.kind,
		icon: index === 0,
		trace: false,
		indent: index === 0 ? 0 : 3,
		bold: index === 0 && entry.kind !== 'output'
	}));
}

export function copyText(entries: ConsoleEntry[]): string {
	let text = '';
	for (const entry of entries) {
		for (const row of rowsFor(entry)) {
			if (row.stamp) text += `${row.stamp} -- `;
			if (row.trace) text += '    ';
			text += `${row.text}\n`;
		}
	}
	return text;
}
