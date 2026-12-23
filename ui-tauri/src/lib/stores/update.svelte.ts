import type { UpdateInfo } from '../../types/backend';
import { system } from '../services/backend';

export type UpdatePhase =
	| 'idle'
	| 'checking'
	| 'available'
	| 'downloading'
	| 'verifying'
	| 'applying'
	| 'ready'
	| 'error';

/** One update flow at a time; the prompt host renders whatever phase this holds. */
class UpdateStore {
	info = $state<UpdateInfo | null>(null);
	phase = $state<UpdatePhase>('idle');
	received = $state(0);
	total = $state(0);
	error = $state('');
	private dismissed = false;
	private cancelling = false;

	get percent(): number {
		if (this.total <= 0) {
			return this.phase === 'verifying' || this.phase === 'applying' ? 100 : 0;
		}
		return Math.min(100, Math.floor((this.received / this.total) * 100));
	}

	async check() {
		if (this.phase !== 'idle') return;
		this.phase = 'checking';
		try {
			this.info = await system.checkUpdate();
		} catch {
			// Update checks are best effort: offline or rate-limited starts continue.
			this.phase = 'idle';
			return;
		}
		this.phase = this.info.available && !this.dismissed ? 'available' : 'idle';
	}

	dismiss() {
		this.dismissed = true;
		this.phase = 'idle';
	}

	progress(phase: string, received: number, total: number) {
		if (phase === 'downloading') this.phase = 'downloading';
		else if (phase === 'verifying') this.phase = 'verifying';
		else if (phase === 'applying') this.phase = 'applying';
		this.received = received;
		if (total > 0) this.total = total;
	}

	async install() {
		if (!this.info?.installable) return;
		this.cancelling = false;
		this.error = '';
		this.received = 0;
		this.total = this.info.assetSize;
		this.phase = 'downloading';
		try {
			await system.downloadUpdate();
			this.phase = 'ready';
		} catch (reason) {
			if (this.cancelling) {
				this.phase = 'available';
				this.received = 0;
				this.total = 0;
				return;
			}
			this.error = reason instanceof Error ? reason.message : String(reason);
			this.phase = 'error';
		}
	}

	async cancel() {
		this.cancelling = true;
		await system.cancelUpdate();
	}

	closeError() {
		this.error = '';
		this.phase = this.info?.available ? 'available' : 'idle';
	}
}

export const update = new UpdateStore();
