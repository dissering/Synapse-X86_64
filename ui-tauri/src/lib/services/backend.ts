import { invoke } from '@tauri-apps/api/core';
import type {
	BackendConsoleMessage,
	BackendExecutionResult,
	BackendResult,
	ClientEntry,
	RuntimeProcess,
	ScriptErrorInfo,
	UpdateInfo
} from '../../types/backend';

export const backend = {
	discoverRuntimes: () => invoke<RuntimeProcess[]>('backend_discover_runtimes'),
	isAttached: (pid: number) => invoke<boolean>('backend_is_attached', { pid }),
	attach: (pid: number) => invoke<BackendResult>('backend_attach', { pid }),
	execute: (pid: number, source: string) =>
		invoke<BackendExecutionResult>('backend_execute', { pid, source }),
	executeSelected: (source: string) =>
		invoke<BackendExecutionResult[]>('backend_execute_selected', { source }),
	pollConsole: (pid: number, afterId: number) =>
		invoke<BackendConsoleMessage[]>('backend_poll_console', { pid, afterId }),
	pollErrors: (pid: number, afterId: number) =>
		invoke<ScriptErrorInfo[]>('backend_poll_errors', { pid, afterId }),
	querySource: (pid: number, source: string) =>
		invoke<string>('backend_query_source', { pid, source }),
	diagnostic: (pid: number) => invoke<string>('backend_diagnostic', { pid }),
	setConsoleEnabled: (pid: number, enabled: boolean) =>
		invoke<boolean>('backend_set_console_enabled', { pid, enabled }),
	pushConsoleEnabled: (enabled: boolean) =>
		invoke<void>('backend_push_console_enabled', { enabled }),
	clientsGet: () => invoke<ClientEntry[]>('backend_clients_get'),
	refreshClients: () => invoke<void>('backend_refresh_clients'),
	setClient: (pid: number, selected: boolean) =>
		invoke<void>('backend_client_set', { pid, selected }),
	removeClient: (pid: number) => invoke<void>('backend_client_remove', { pid }),
	captureClient: (pid: number) => invoke<string | null>('backend_capture_client', { pid }),
	headshot: (userId: number) => invoke<string>('fetch_player_headshot', { userId }),
	killClient: (pid: number) => invoke<void>('backend_kill_client', { pid }),
	executorPayloadAvailable: () => invoke<boolean>('executor_payload_available')
};

export const system = {
	checkUpdate: () => invoke<UpdateInfo>('check_update'),
	downloadUpdate: () => invoke<void>('download_update'),
	cancelUpdate: () => invoke<void>('cancel_update'),
	appVersion: () => invoke<string>('app_version'),
	exitApp: () => invoke<void>('exit_app'),
	openWindow: (kind: string) => invoke<void>('window_open', { kind })
};
