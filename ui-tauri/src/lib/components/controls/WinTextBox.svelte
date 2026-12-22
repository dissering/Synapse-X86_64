<script lang="ts">
	let {
		value = $bindable(''),
		placeholder = '',
		password = false,
		align = 'left',
		fontSize = '9pt',
		fontFamily = "'Segoe UI', sans-serif",
		fontWeight = '400',
		width,
		height = 22,
		background = 'var(--textbox-bg)',
		color = 'var(--textbox-fg)',
		border = false,
		readonly = false,
		onkeydown,
		oninput
	}: {
		value?: string;
		placeholder?: string;
		password?: boolean;
		align?: 'left' | 'center' | 'right';
		fontSize?: string;
		fontFamily?: string;
		fontWeight?: string;
		width?: number | string;
		height?: number;
		background?: string;
		color?: string;
		border?: boolean;
		readonly?: boolean;
		onkeydown?: (event: KeyboardEvent) => void;
		oninput?: (value: string) => void;
	} = $props();
</script>

<input
	class="text"
	type={password ? 'password' : 'text'}
	bind:value
	{placeholder}
	{readonly}
	style:width={typeof width === 'number' ? `${width}px` : width}
	style:height={`${height}px`}
	style:text-align={align}
	style:font-size={fontSize}
	style:font-family={fontFamily}
	style:font-weight={fontWeight}
	style:background
	style:color
	style:border={border ? '1px solid #808080' : 'none'}
	onkeydown={(event) => onkeydown?.(event)}
	oninput={() => oninput?.(value)}
/>

<style>
	.text {
		outline: none;
		padding: 0 2px;
		min-width: 0;
	}
	.text::placeholder {
		color: #9a9a9a;
		opacity: 1;
	}
</style>
