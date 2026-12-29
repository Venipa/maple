import { cloudflare } from '@cloudflare/vite-plugin';
import { tanstackStart } from '@tanstack/react-start/plugin/vite';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { fumadocsMdx } from 'fumadocs-mdx/vite';
import { createHash } from 'node:crypto';
import { readdirSync } from 'node:fs';
import { mkdir, readFile, stat, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { defineConfig, type Plugin } from 'vite';

const HOUR = 60 * 60 * 1000;
const CACHE = join(import.meta.dirname, 'node_modules/.cache/maple-github');

/** Dev only: `/__github/*` is api.github.com with every answer kept on disk for an hour,
 *  so reloading the site does not spend the unauthenticated rate limit. A stale copy is
 *  served when GitHub errors. */
function githubCache(): Plugin {
	return {
		name: 'maple-github-cache',
		apply: 'serve',
		configureServer(server) {
			server.middlewares.use('/__github', async (req, res) => {
				const path = req.url ?? '/';
				const file = join(CACHE, `${createHash('sha1').update(path).digest('hex')}.json`);
				const age = await stat(file).then((s) => Date.now() - s.mtimeMs, () => Infinity);
				const send = (status: number, body: string) => {
					res.statusCode = status;
					res.setHeader('content-type', 'application/json');
					res.end(body);
				};
				if (age < HOUR) return send(200, await readFile(file, 'utf8'));
				try {
					const answer = await fetch(`https://api.github.com${path}`, {
						headers: { accept: 'application/vnd.github+json', 'user-agent': 'maple-site-dev' }
					});
					if (!answer.ok) throw new Error(String(answer.status));
					const body = await answer.text();
					await mkdir(CACHE, { recursive: true });
					await writeFile(file, body);
					send(200, body);
				} catch {
					if (age !== Infinity) send(200, await readFile(file, 'utf8'));
					else send(502, '{"message":"GitHub is not reachable and nothing is cached"}');
				}
			});
		}
	};
}

/** `VITE_STATIC=1` builds the site as plain files for GitHub Pages: no Worker, every page
 *  prerendered, and the theme files the app installs written to `/api/theme/<id>`. */
const STATIC = process.env.VITE_STATIC === '1';
const SITE = 'https://maple.youtube-music.app';

/** Every community theme's id: a file's name, or a folder's for a family of variants. */
function themeIds(): string[] {
	return readdirSync(join(import.meta.dirname, 'src/lib/themes'), { withFileTypes: true }).map((entry) =>
		entry.isDirectory() ? entry.name : entry.name.replace(/\.json$/, '')
	);
}

/** Whether a prerendered path belongs in the sitemap: pages only, once each, without data files. */
function listed(path: string): boolean {
	return !path.includes('#') && !path.startsWith('/api/') && !(path.endsWith('/') && path !== '/') && path !== '/404';
}

/** The tags of every published release and prerelease, so the changelog leaves out drafts and
 *  Unreleased. Null when GitHub cannot be asked; the page then shows every dated version. */
async function publishedTags(): Promise<string[] | null> {
	try {
		const token = process.env.GITHUB_TOKEN;
		const res = await fetch('https://api.github.com/repos/Venipa/maple/releases?per_page=100', {
			headers: {
				accept: 'application/vnd.github+json',
				'user-agent': 'maple-site-build',
				...(token ? { authorization: `Bearer ${token}` } : {})
			}
		});
		if (!res.ok) throw new Error(`GitHub answered ${res.status}`);
		const releases: { tag_name: string; draft: boolean }[] = await res.json();
		return releases.filter((release) => !release.draft).map((release) => release.tag_name);
	} catch (error) {
		console.warn(`changelog: cannot list the published releases, showing every version (${error})`);
		return null;
	}
}

export default defineConfig(async () => ({
	define: { __PUBLISHED_TAGS__: JSON.stringify(await publishedTags()) },
	plugins: [
		githubCache(),
		fumadocsMdx(),
		tailwindcss(),
		!STATIC && cloudflare({ viteEnvironment: { name: 'ssr' } }),
		tanstackStart(
			STATIC
				? {
						server: { entry: 'server.static.ts' },
						// `/docs/sound.html` rather than a folder, so Pages serves `/docs/sound` without a redirect
						prerender: {
							enabled: true,
							crawlLinks: true,
							failOnError: true,
							autoSubfolderIndex: false,
							onSuccess: ({ page }) => (listed(page.path) ? undefined : { sitemap: { exclude: true } })
						},
						pages: [
							// `/docs` and `/themes` are also folders, so each gets an index.html besides its .html
							{ path: '/docs/' },
							{ path: '/themes/' },
							{ path: '/api/search' },
							{ path: '/404', prerender: { enabled: true, outputPath: '/404.html' } },
							...themeIds().map((id) => ({ path: `/api/theme/${id}` }))
						],
						sitemap: { enabled: true, host: SITE }
					}
				: {}
		),
		react()
	],
	// the two Rybbit values reach the browser under the repository secrets' names; exact names, so
	// the app's MAPLE_RYBBIT_KEY can never land in the bundle
	envPrefix: ['VITE_', 'MAPLE_RYBBIT_HOST', 'MAPLE_RYBBIT_SITE_ID'],
	resolve: { tsconfigPaths: true }
}));
