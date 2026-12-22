import { settingsService } from '../services/settings';

type ThemeNode = Record<string, unknown>;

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

class ThemeStore {
	data = $state<ThemeNode>({});
	loaded = $state(false);

	async load() {
		this.data = await settingsService.theme();
		this.loaded = true;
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
		return {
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
	}

	styleString(sectionName: string): string {
		const section = node(this.data, sectionName) ?? {};
		const variables = Object.entries(this.variables(sectionName)).map(
			([key, value]) => `${key}: ${value};`
		);
		const background = text(section, 'BackgroundImageUrl', '');
		if (/^https?:\/\//i.test(background)) {
			variables.push(
				`background-image: url("${background}");`,
				'background-size: 100% 100%;',
				'background-repeat: no-repeat;'
			);
		}
		return variables.join(' ');
	}

	/** The theme's Logo image when it is an http(s) URL, else the bundled icon. */
	logoFor(sectionName: string, fallback: string): string {
		const section = node(this.data, sectionName) ?? {};
		const url = text(section, 'Logo.BackgroundImageUrl', '');
		return /^https?:\/\//i.test(url) ? url : fallback;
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
		return this.showVersion ? `${this.exploitName} - v0.3.4` : this.exploitName;
	}
}

export const theme = new ThemeStore();
