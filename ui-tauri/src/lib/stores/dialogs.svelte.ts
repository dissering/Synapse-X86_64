export type MessageBoxIcon = 'none' | 'info' | 'warning' | 'error' | 'question';
export type MessageBoxButtons = 'ok' | 'yesno';

export interface MessageBoxState {
	title: string;
	message: string;
	buttons: MessageBoxButtons;
	icon: MessageBoxIcon;
}

export interface InputBoxState {
	title: string;
	prompt: string;
	value: string;
}

class DialogStore {
	messageBox = $state<MessageBoxState | null>(null);
	inputBox = $state<InputBoxState | null>(null);
	private messageResolver: ((value: boolean) => void) | null = null;
	private inputResolver: ((value: string | null) => void) | null = null;

	showMessage(
		message: string,
		title = 'Synapse X',
		icon: MessageBoxIcon = 'info'
	): Promise<void> {
		return this.show(message, title, 'ok', icon).then(() => undefined);
	}

	confirm(
		message: string,
		title = 'Confirm',
		icon: MessageBoxIcon = 'warning'
	): Promise<boolean> {
		return this.show(message, title, 'yesno', icon);
	}

	private show(
		message: string,
		title: string,
		buttons: MessageBoxButtons,
		icon: MessageBoxIcon
	): Promise<boolean> {
		this.messageResolver?.(false);
		this.messageBox = { title, message, buttons, icon };
		return new Promise<boolean>((resolve) => {
			this.messageResolver = resolve;
		});
	}

	answer(value: boolean) {
		this.messageBox = null;
		const resolver = this.messageResolver;
		this.messageResolver = null;
		resolver?.(value);
	}

	prompt(
		prompt: string,
		title = 'Input',
		value = ''
	): Promise<string | null> {
		this.inputResolver?.(null);
		this.inputBox = { title, prompt, value };
		return new Promise<string | null>((resolve) => {
			this.inputResolver = resolve;
		});
	}

	submitInput(value: string | null) {
		this.inputBox = null;
		const resolver = this.inputResolver;
		this.inputResolver = null;
		resolver?.(value);
	}
}

export const dialogs = new DialogStore();
