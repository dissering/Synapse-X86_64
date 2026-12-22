export interface AceApi {
	getText: () => string;
	setText: (text: string) => void;
	clear: () => void;
	setTheme: (theme: string) => void;
	resize: () => void;
	focus: () => void;
}
