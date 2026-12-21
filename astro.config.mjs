import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

const siteUrl = process.env.SITE_URL
	? new URL(process.env.SITE_URL)
	: new URL('https://2716190547.github.io/Rplayer/');

export default defineConfig({
	site: siteUrl.origin,
	base: siteUrl.pathname,
	trailingSlash: 'always',
	devToolbar: { enabled: false },
	integrations: [
		starlight({
			title: 'Rplayer',
			description:
				'Cross-platform, GPU-native music player built with Rust and Rune for macOS, Windows, Linux, iOS, Android, and WebAssembly.',
			disable404Route: true,
			favicon: '/favicon.svg',
			logo: {
				light: './src/assets/logo-light.svg',
				dark: './src/assets/logo-dark.svg',
			},
			defaultLocale: 'root',
			locales: {
				root: { label: 'English', lang: 'en' },
				'zh-cn': { label: '简体中文', lang: 'zh-CN' },
			},
			social: [
				{
					icon: 'github',
					label: 'GitHub',
					href: 'https://github.com/2716190547/Rplayer',
				},
			],
			customCss: ['./src/styles/docs.css'],
			components: {
				Head: './src/components/DocsHead.astro',
			},
			expressiveCode: {
				themes: ['vitesse-dark', 'vitesse-light'],
				defaultProps: {
					frame: 'code',
				},
				styleOverrides: {
					borderRadius: '0.5rem',
					borderWidth: '1px',
					borderColor: 'var(--sl-color-hairline-light)',
					codeFontFamily: 'var(--__sl-font-mono)',
					codeFontSize: '0.875rem',
					codeLineHeight: '1.65',
					codeBackground: 'var(--rp-code-bg)',
					frames: {
						frameBoxShadowCssValue: 'none',
						editorBackground: 'var(--rp-code-bg)',
						terminalBackground: 'var(--rp-code-bg)',
						editorTabBarBackground: 'var(--rp-chrome)',
						editorTabBarBorderBottomColor: 'var(--sl-color-hairline-light)',
						editorActiveTabBackground: 'var(--rp-code-bg)',
						editorActiveTabIndicatorTopColor: 'var(--sl-color-accent)',
						terminalTitlebarBackground: 'var(--rp-chrome)',
						terminalTitlebarBorderBottomColor: 'var(--sl-color-hairline-light)',
						inlineButtonForeground: 'var(--sl-color-gray-3)',
						inlineButtonBorder: 'var(--sl-color-hairline-light)',
					},
				},
			},
			sidebar: [
				{
					label: 'Get Started',
					translations: { 'zh-CN': '开始使用' },
					items: [{ slug: 'guide/quickstart' }, { slug: 'download' }],
				},
				{
					label: 'User Guide',
					translations: { 'zh-CN': '使用指南' },
					items: [
						{ slug: 'guide/features' },
						{ slug: 'guide/lyrics' },
						{ slug: 'guide/build' },
					],
				},
				{
					label: 'Help & Releases',
					translations: { 'zh-CN': '帮助与发布' },
					items: [{ slug: 'guide/faq' }, { slug: 'changelog' }],
				},
			],
		}),
	],
});
