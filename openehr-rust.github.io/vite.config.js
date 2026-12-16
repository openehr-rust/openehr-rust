import adapter from '@sveltejs/adapter-static';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';
import { sveltekit } from '@sveltejs/kit/vite';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';

export default defineConfig({
	resolve: {
		alias: {
			// Lily's pickers import their building blocks from the npm package.
			// The site vendors those too (bin/sync-lily.mjs), so the name points
			// at the vendored copies rather than adding a dependency.
			'@lilydesignsystem/svelte-headless': fileURLToPath(
				new URL('./src/lib/lily/headless.js', import.meta.url)
			)
		}
	},
	plugins: [
		sveltekit({
			// The vendored Lily components are written in TypeScript.
			preprocess: vitePreprocess(),

			// GitHub Pages serves plain files: prerender everything.
			adapter: adapter({
				pages: 'build',
				assets: 'build',
				fallback: '404.html',
				strict: true
			}),

			prerender: {
				handleHttpError: 'fail',
				// The specification cross-links headings across many files; a stale
				// anchor is worth a warning, not a failed publish.
				handleMissingId: 'warn'
			}
		})
	]
});
