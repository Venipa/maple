import { cloudflare } from '@cloudflare/vite-plugin';
import { tanstackStart } from '@tanstack/react-start/plugin/vite';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { fumadocsMdx } from 'fumadocs-mdx/vite';
import { createHash } from 'node:crypto';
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

export default defineConfig({
	plugins: [
		githubCache(),
		fumadocsMdx(),
		tailwindcss(),
		cloudflare({ viteEnvironment: { name: 'ssr' } }),
		tanstackStart(),
		react()
	],
	resolve: { tsconfigPaths: true }
});
