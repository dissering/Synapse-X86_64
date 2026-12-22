export interface ScriptbloxScript {
	id: string;
	slug: string;
	title: string;
	gameName: string;
	gameId: number | null;
	features: string;
	script: string;
	imageUri: string | null;
	isVerified: boolean;
	isPatched: boolean;
	isUniversal: boolean;
	requiresKey: boolean;
	views: number;
}

export interface ScriptbloxPage {
	page: number;
	totalPages: number;
	nextPage: number | null;
	scripts: ScriptbloxScript[];
}
