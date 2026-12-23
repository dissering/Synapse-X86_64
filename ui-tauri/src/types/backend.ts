export interface RuntimeProcess {
	pid: number;
	startTimeUtc: string;
	workingSetBytes: number;
}

export interface BackendResult {
	pid: number;
	success: boolean;
	message: string;
}

export interface BackendExecutionResult extends BackendResult {
	output: string;
}

export interface BackendConsoleMessage {
	pid: number;
	id: number;
	level: number;
	text: string;
}

export type ScriptErrorKind = 'syntax' | 'runtime' | 'timeout' | 'environment' | 'internal';

export interface ScriptErrorInfo {
	pid: number;
	id: number;
	kind: ScriptErrorKind;
	source: string;
	message: string;
	traceback: string;
	timestampUtc: string;
}

export interface ClientEntry {
	pid: number;
	selected: boolean;
}

export type ConsoleEntryKind = 'output' | 'warning' | 'error';

export interface ConsoleEntry {
	kind: ConsoleEntryKind;
	pid: number | null;
	source: string;
	text: string;
	timestampUtc: string;
	errorReport: ScriptErrorInfo | null;
}

export interface UpdateInfo {
	available: boolean;
	currentVersion: string;
	latestVersion: string;
	releaseUrl: string;
	installable: boolean;
	assetName: string;
	assetSize: number;
}

export interface TabData {
	name: string;
	content: string;
	fileName: string;
}
