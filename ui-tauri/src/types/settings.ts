export interface ThemeSettings {
	/** Copied media path under %LOCALAPPDATA%\Synapse X\theme\media, or empty. */
	backgroundPath: string;
	/** Opacity of the background layer, 0-100. */
	backgroundOpacity: number;
	/** Overlay colour drawn over the background for readability. */
	dimColor: string;
	/** Overlay opacity, 0-100. */
	dimOpacity: number;
	accentColor: string;
	textColor: string;
	/** Panel corner radius in pixels; 0 keeps the square WinForms look. */
	cornerRadius: number;
}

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
	theme: ThemeSettings;
}

export const DEFAULT_THEME_SETTINGS: ThemeSettings = {
	backgroundPath: '',
	backgroundOpacity: 100,
	dimColor: '#000000',
	dimOpacity: 0,
	accentColor: '#2c3e4e',
	textColor: '#ffffff',
	cornerRadius: 0
};

export const DEFAULT_SETTINGS: Settings = {
	autoInject: false,
	tabClosingPrompt: true,
	clearEditorPrompt: true,
	topMost: true,
	unlockFps: false,
	editorTheme: 'tomorrow_night_eighties',
	currentKey: '',
	consoleEnabled: true,
	mcpEnabled: true,
	theme: { ...DEFAULT_THEME_SETTINGS }
};
