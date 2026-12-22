export interface Settings {
	autoInject: boolean;
	tabClosingPrompt: boolean;
	clearEditorPrompt: boolean;
	topMost: boolean;
	unlockFps: boolean;
	editorTheme: string;
	currentKey: string;
	consoleEnabled: boolean;
	mcpEnabled: boolean;
}

export const DEFAULT_SETTINGS: Settings = {
	autoInject: false,
	tabClosingPrompt: true,
	clearEditorPrompt: true,
	topMost: true,
	unlockFps: false,
	editorTheme: 'tomorrow_night_eighties',
	currentKey: '',
	consoleEnabled: true,
	mcpEnabled: true
};
