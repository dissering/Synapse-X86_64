import { settings } from './settings.svelte';
import { settingsService } from '../services/settings';
import { system } from '../services/backend';
import { DEFAULT_THEME_SETTINGS, type ThemeSettings } from '../../types/settings';

type ThemeNode = Record<string, unknown>;

/** ACE ships these theme modules; the editor loads them from /editor. */
export const ACE_THEMES = [
	'tomorrow_night_eighties',
	'tomorrow_night',
	'tomorrow_night_blue',
	'tomorrow_night_bright',
	'chrome',
	'clouds',
	'crimson_editor',
	'dawn',
	'dreamweaver',
	'eclipse',
	'github',
	'iplastic',
	'katzenmilch',
	'kuroir',
	'solarized_light',
	'sqlserver',
	'textmate',
	'tomorrow',
	'xcode',
	'ambiance',
	'chaos',
	'clouds_midnight',
	'cobalt',
	'dracula',
	'gob',
	'gruvbox',
	'idle_fingers',
	'kr_theme',
	'merbivore',
	'merbivore_soft',
	'mono_industrial',
	'monokai',
	'pastel_on_dark',
	'solarized_dark',
	'terminal',
	'twilight'
];

export const IMAGE_EXTENSIONS = ['png', 'jpg', 'jpeg', 'webp'];
export const VIDEO_EXTENSIONS = ['mp4', 'webm'];

export type BackgroundKind = 'none' | 'image' | 'video';

function color(value: unknown, fallback: string): string {
	if (typeof value !== 'string') return fallback;
	const parts = value.split(',').map((part) => Number.parseInt(part.trim(), 10));
	if (parts.length === 3 && parts.every((part) => Number.isFinite(part))) {
		return `rgb(${parts[0]}, ${parts[1]}, ${parts[2]})`;
	}
	if (parts.length === 4 && parts.every((part) => Number.isFinite(part))) {
		return `rgba(${parts[0]}, ${parts[1]}, ${parts[2]}, ${parts[3] / 255})`;
	}
	return fallback;
}

function node(root: ThemeNode, path: string): ThemeNode | undefined {
	let current: unknown = root;
	for (const key of path.split('.')) {
		if (!current || typeof current !== 'object') return undefined;
		current = (current as ThemeNode)[key];
	}
	return current && typeof current === 'object' ? (current as ThemeNode) : undefined;
}

function text(root: ThemeNode, path: string, fallback: string): string {
	const value = path
		.split('.')
		.reduce<unknown>((current, key) => {
			if (!current || typeof current !== 'object') return undefined;
			return (current as ThemeNode)[key];
		}, root);
	return typeof value === 'string' ? value : fallback;
}

function hexColor(value: unknown, fallback: string): string {
	return typeof value === 'string' && /^#[0-9a-f]{6}$/i.test(value)
		? value.toLowerCase()
		: fallback;
}

function percent(value: unknown, fallback: number): number {
	const number = typeof value === 'number' ? value : Number(value);
	if (!Number.isFinite(number)) return fallback;
	return Math.min(100, Math.max(0, Math.round(number)));
}

function radius(value: unknown): number {
	const number = typeof value === 'number' ? value : Number(value);
	if (!Number.isFinite(number)) return 0;
	return Math.min(24, Math.max(0, Math.round(number)));
}

/** Accepts whatever settings.bin or an older backend handed over. */
export function normalizeTheme(value: unknown): ThemeSettings {
	const record = value && typeof value === 'object' ? (value as Record<string, unknown>) : {};
	const backgroundPath = typeof record.backgroundPath === 'string' ? record.backgroundPath : '';
	// Pre-v3 files had no surface sliders; they auto-faded the shell and
	// panels while a background was set, so keep that look as the default.
	const legacyForm = backgroundPath ? 40 : 100;
	const legacyPanel = backgroundPath ? 60 : 100;
	const opacity = (key: string, fallback: number) =>
		record[key] === undefined ? fallback : percent(record[key], fallback);
	return {
		backgroundPath,
		backgroundOpacity: percent(record.backgroundOpacity, DEFAULT_THEME_SETTINGS.backgroundOpacity),
		dimColor: hexColor(record.dimColor, DEFAULT_THEME_SETTINGS.dimColor),
		dimOpacity: percent(record.dimOpacity, DEFAULT_THEME_SETTINGS.dimOpacity),
		accentColor: hexColor(record.accentColor, DEFAULT_THEME_SETTINGS.accentColor),
		textColor: hexColor(record.textColor, DEFAULT_THEME_SETTINGS.textColor),
		cornerRadius: radius(record.cornerRadius),
		formOpacity: opacity('formOpacity', legacyForm),
		topbarOpacity: opacity('topbarOpacity', legacyPanel),
		panelOpacity: opacity('panelOpacity', legacyPanel),
		buttonOpacity: opacity('buttonOpacity', 100),
		listOpacity: opacity('listOpacity', 100),
		tabOpacity: opacity('tabOpacity', 100),
		inputOpacity: opacity('inputOpacity', 100),
		editorOpacity: opacity('editorOpacity', 100)
	};
}

/**
 * The URL scheme of a stored path, or null for a plain filesystem path.
 * A one-letter scheme followed by a slash is a Windows drive, not a scheme.
 */
export function schemeOf(value: string): string | null {
	const match = /^([a-zA-Z][a-zA-Z0-9+.-]*):/.exec(value);
	if (!match) return null;
	const scheme = match[1].toLowerCase();
	if (scheme.length === 1 && /^[\\/]/.test(value.slice(2))) return null;
	return scheme;
}

export function backgroundKind(path: string): BackgroundKind {
	if (!path) return 'none';
	const name = path.split(/[\\/]/).pop() ?? '';
	const extension = name.includes('.') ? name.split('.').pop()!.toLowerCase() : '';
	if (VIDEO_EXTENSIONS.includes(extension)) return 'video';
	if (IMAGE_EXTENSIONS.includes(extension)) return 'image';
	return 'none';
}

function withAlpha(value: string, alpha: number): string {
	if (alpha >= 1) return value;
	if (alpha < 0) alpha = 0;
	const hex = /^#([0-9a-f]{6})$/i.exec(value.trim());
	if (hex) {
		const number = Number.parseInt(hex[1], 16);
		const red = (number >> 16) & 0xff;
		const green = (number >> 8) & 0xff;
		const blue = number & 0xff;
		return `rgba(${red}, ${green}, ${blue}, ${alpha.toFixed(3)})`;
	}
	const match = /^rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/i.exec(value);
	if (!match) return value;
	return `rgba(${match[1]}, ${match[2]}, ${match[3]}, ${alpha.toFixed(3)})`;
}

function alphaPercent(value: number): number {
	return Math.min(100, Math.max(0, value)) / 100;
}

/** Moves a #rrggbb colour towards white (positive) or black (negative). */
export function shadeHex(value: string, amount: number): string {
	const match = /^#([0-9a-f]{6})$/i.exec(value);
	if (!match) return value;
	const number = Number.parseInt(match[1], 16);
	const channel = (shift: number) => {
		const base = (number >> shift) & 0xff;
		const next = amount >= 0 ? base + (255 - base) * amount : base * (1 + amount);
		return Math.round(Math.min(255, Math.max(0, next)));
	};
	return `#${[channel(16), channel(8), channel(0)]
		.map((part) => part.toString(16).padStart(2, '0'))
		.join('')}`;
}

class ThemeStore {
	data = $state<ThemeNode>({});
	loaded = $state(false);
	/** Running executable version, read from the backend at load. */
	version = $state('');
	/** Draft from the theme picker; null when the saved theme is in charge. */
	preview = $state<ThemeSettings | null>(null);

	async load() {
		const [data, version] = await Promise.all([
			settingsService.theme(),
			system.appVersion().catch(() => '')
		]);
		this.data = data;
		if (version) this.version = version;
		this.loaded = true;
	}

	get user(): ThemeSettings {
		return this.preview ?? normalizeTheme(settings.value.theme);
	}

	get hasBackground(): boolean {
		return this.user.backgroundPath.length > 0;
	}

	/** Writes the user theme onto :root as CSS custom properties. */
	apply() {
		if (typeof document === 'undefined') return;
		const user = this.user;
		const root = document.documentElement.style;
		root.setProperty('--theme-accent', user.accentColor);
		root.setProperty('--theme-text', user.textColor);
		root.setProperty('--theme-radius', `${user.cornerRadius}px`);
		root.setProperty('--theme-panel-alpha', String(alphaPercent(user.panelOpacity)));
		root.setProperty('--theme-shell-alpha', String(alphaPercent(user.formOpacity)));
		root.setProperty('--theme-topbar-alpha', String(alphaPercent(user.topbarOpacity)));
		root.setProperty('--theme-button-alpha', String(alphaPercent(user.buttonOpacity)));
		root.setProperty('--theme-list-alpha', String(alphaPercent(user.listOpacity)));
		root.setProperty('--theme-editor-opacity', String(alphaPercent(user.editorOpacity)));
		root.setProperty('--theme-tab-alpha', String(alphaPercent(user.tabOpacity)));
		root.setProperty('--theme-input-alpha', String(alphaPercent(user.inputOpacity)));
		if (user.accentColor !== DEFAULT_THEME_SETTINGS.accentColor) {
			root.setProperty('--button-hover', user.accentColor);
			root.setProperty('--button-press', shadeHex(user.accentColor, -0.25));
			root.setProperty('--theme-accent-press', shadeHex(user.accentColor, -0.25));
		} else {
			root.removeProperty('--button-hover');
			root.removeProperty('--button-press');
			root.removeProperty('--theme-accent-press');
		}
	}

	/** CSS custom properties for one WinForms form section. */
	variables(sectionName: string): Record<string, string> {
		const section = node(this.data, sectionName) ?? {};
		const button = node(section, 'Button');
		const listbox = node(section, 'ListBox');
		const tab = node(section, 'TabControl');
		const checkbox = node(section, 'CheckBox');
		const combo = node(section, 'ComboBox');
		const textbox = node(section, 'TextBox');
		const rich = node(section, 'RichTextBox');
		const panel = node(section, 'Panel');
		const mainPanel = node(section, 'mainPanel');
		const topBar = node(section, 'TopBar');
		const title = node(section, 'synlabel');
		const label = node(section, 'Label');
		const variables: Record<string, string> = {
			'--form-bg': color(section.BackColor, '#333333'),
			'--topbar-bg': color(topBar?.BackColor, '#3d3d3d'),
			'--title-fg': color(title?.ForeColor, '#ffffff'),
			'--panel-bg': color(panel?.BackColor, '#3d3d3d'),
			'--main-panel-bg': color(mainPanel?.BackColor, '#1e1e1e'),
			'--button-bg': color(button?.BackColor, '#3d3d3d'),
			'--button-fg': color(button?.ForeColor, '#ffffff'),
			'--button-hover': color(button?.HoverColor, '#2c3e4e'),
			'--button-press': color(button?.ClickColor, '#364858'),
			'--list-bg': color(listbox?.BackColor, '#3d3d3d'),
			'--list-fg': color(listbox?.ForeColor, '#ffffff'),
			'--tab-bg': color(tab?.BackColor, '#3d3d3d'),
			'--tab-fg': color(tab?.ForeColor, '#ffffff'),
			'--label-fg': color(label?.ForeColor, '#ffffff'),
			'--checkbox-fg': color(checkbox?.ForeColor, '#ffffff'),
			'--combo-bg': color(combo?.BackColor, '#3d3d3d'),
			'--combo-fg': color(combo?.ForeColor, '#ffffff'),
			'--textbox-bg': color(textbox?.BackColor, '#3d3d3d'),
			'--textbox-fg': color(textbox?.ForeColor, '#ffffff'),
			'--rich-bg': color(rich?.BackColor, '#1e1e1e'),
			'--rich-fg': color(rich?.ForeColor, '#ffffff')
		};

		const user = this.user;
		// Defaults leave the WinForms palette exactly as it was; a chosen
		// colour is layered over every foreground the section defines.
		if (user.textColor !== DEFAULT_THEME_SETTINGS.textColor) {
			for (const key of [
				'--title-fg',
				'--label-fg',
				'--checkbox-fg',
				'--list-fg',
				'--tab-fg',
				'--button-fg',
				'--combo-fg',
				'--textbox-fg',
				'--rich-fg'
			]) {
				variables[key] = user.textColor;
			}
		}
		if (user.accentColor !== DEFAULT_THEME_SETTINGS.accentColor) {
			variables['--button-hover'] = user.accentColor;
			variables['--button-press'] = shadeHex(user.accentColor, -0.25);
		}

		const formAlpha = alphaPercent(user.formOpacity);
		const topbarAlpha = alphaPercent(user.topbarOpacity);
		const panelAlpha = alphaPercent(user.panelOpacity);
		const buttonAlpha = alphaPercent(user.buttonOpacity);
		const listAlpha = alphaPercent(user.listOpacity);
		const tabAlpha = alphaPercent(user.tabOpacity);
		const inputAlpha = alphaPercent(user.inputOpacity);
		variables['--form-bg'] = withAlpha(variables['--form-bg'], formAlpha);
		variables['--topbar-bg'] = withAlpha(variables['--topbar-bg'], topbarAlpha);
		variables['--panel-bg'] = withAlpha(variables['--panel-bg'], panelAlpha);
		variables['--main-panel-bg'] = withAlpha(variables['--main-panel-bg'], panelAlpha);
		variables['--button-bg'] = withAlpha(variables['--button-bg'], buttonAlpha);
		variables['--list-bg'] = withAlpha(variables['--list-bg'], listAlpha);
		variables['--tab-bg'] = withAlpha(variables['--tab-bg'], tabAlpha);
		variables['--tab-item-bg'] = withAlpha('#6f6f6f', tabAlpha);
		variables['--tab-item-selected'] = withAlpha('#818181', tabAlpha);
		variables['--tab-item-hover'] = withAlpha('#787878', tabAlpha);
		variables['--tab-add-color'] = withAlpha('#454545', tabAlpha);
		variables['--combo-bg'] = withAlpha(variables['--combo-bg'], inputAlpha);
		variables['--textbox-bg'] = withAlpha(variables['--textbox-bg'], inputAlpha);
		variables['--rich-bg'] = withAlpha(variables['--rich-bg'], inputAlpha);
		variables['--editor-opacity'] = String(alphaPercent(user.editorOpacity));
		return variables;
	}

	styleString(sectionName: string): string {
		const section = node(this.data, sectionName) ?? {};
		const variables = Object.entries(this.variables(sectionName)).map(
			([key, value]) => `${key}: ${value};`
		);
		const background = text(section, 'BackgroundImageUrl', '');
		if (/^https:\/\//i.test(background)) {
			variables.push(
				`background-image: url("${background}");`,
				'background-size: 100% 100%;',
				'background-repeat: no-repeat;'
			);
		}
		return variables.join(' ');
	}

	/** The theme's Logo image when it is an https URL, else the bundled icon. */
	logoFor(sectionName: string, fallback: string): string {
		const section = node(this.data, sectionName) ?? {};
		const url = text(section, 'Logo.BackgroundImageUrl', '');
		return /^https:\/\//i.test(url) ? url : fallback;
	}

	get exploitName(): string {
		const value = this.data.ExploitName;
		return typeof value === 'string' && value ? value : 'Synapse X';
	}

	get showVersion(): boolean {
		return this.data.ShowVersion === true;
	}

	/** FinishedExpTop in Form1.cs. */
	get appTitle(): string {
		return this.showVersion ? `${this.exploitName} - ${this.version}` : this.exploitName;
	}
}

export const theme = new ThemeStore();
