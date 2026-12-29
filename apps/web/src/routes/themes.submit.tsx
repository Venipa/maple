import { seo } from '@/lib/seo';
import { ScrollArea } from '@/components/ui/scroll-area';
import { SiteLayout } from '@/components/site';
import { ThemeWindow } from '@/components/themes/theme-window';
import { names, submit as manual, themes, variant, type ThemeVariant } from '@/lib/data/themes';
import { check, family, read, slug, slugged, VARIANT_LIMIT } from '@/lib/theme-file';
import { createFileRoute } from '@tanstack/react-router';
import { useEffect, useMemo, useRef, useState } from 'react';

export const Route = createFileRoute('/themes/submit')({
	head: () =>
		seo({
			title: 'Submit a theme · Maple',
			description: 'Send a Maple theme to the community gallery. A pull request opens for you.',
			path: '/themes/submit'
		}),
	component: Submit
});

/** A theme file the visitor added, by its file name inside the theme's folder. */
type Added = { stem: string; source: string; text: string };

/** The static site has no Worker to open the pull request, so it only links to GitHub. */
const STATIC = import.meta.env.VITE_STATIC === '1';

/** What the worker answers. A dry run means it has no app key and filed nothing. */
type Outcome = { url: string } | { dry: true; branch: string; title: string; body: string; files: Record<string, string> };

type Turnstile = { render(el: HTMLElement, options: Record<string, unknown>): string; reset(id: string): void };
const turnstile = () => (window as unknown as { turnstile?: Turnstile }).turnstile;

/** Turnstile's always-passing test key, used when the build has no site key. The worker only accepts its tokens while it has no secret, which is the local dry run. */
const TEST_KEY = '1x00000000000000000000AA';
const SITE_KEY: string = import.meta.env.VITE_TURNSTILE_SITE_KEY || TEST_KEY;
const taken = new Set(themes.map((t) => t.id));

function fail(reason: string): never {
	throw new Error(`${reason[0].toUpperCase()}${reason.slice(1)}.`);
}

const field = 'h-11 w-full rounded-lg bg-fd-secondary px-3 outline-none focus-visible:ring-2 focus-visible:ring-fd-ring';
const label = 'mb-2 font-semibold';

function Submit() {
	const [added, setAdded] = useState<Added[]>([]);
	const [pasting, setPasting] = useState(false);
	const [pasted, setPasted] = useState('');
	const [dragging, setDragging] = useState(false);
	const [typed, setTyped] = useState<string | null>(null);
	const [github, setGithub] = useState('');
	const [tested, setTested] = useState(false);
	const [rights, setRights] = useState(false);
	const [token, setToken] = useState('');
	const [sending, setSending] = useState(false);
	const [failure, setFailure] = useState('');
	const [outcome, setOutcome] = useState<Outcome | null>(null);
	const [shown, setShown] = useState(0);
	const [widgetBroken, setWidgetBroken] = useState(false);
	const widget = useRef<HTMLDivElement>(null);
	const widgetId = useRef<string | undefined>(undefined);

	/** The id the files suggest: the shared words of the variant names, or the one theme's name. */
	const suggested = useMemo(() => {
		const titles = added.flatMap((file) => {
			try {
				return [read(file.text, fail).name];
			} catch {
				return [];
			}
		});
		return titles.length ? slug(family('', titles).name || titles[0]) : '';
	}, [added]);
	const id = typed ?? suggested;

	/** The theme as the gallery would build it, or the first reason it would not. */
	const result = useMemo((): { variants: ThemeVariant[]; name: string } | { problem: string } => {
		if (!added.length) return { problem: '' };
		if (!id) return { problem: 'Give the theme an id.' };
		if (!slugged(id)) return { problem: 'The id must be lowercase words joined by hyphens, at most 40 characters.' };
		if (taken.has(id)) return { problem: `A theme called "${id}" is already in the gallery.` };
		try {
			const single = added.length === 1;
			const files = check(id, added.map((file) => [single ? null : file.stem, file.text]), fail);
			const variants = files.map(([stem, file]) => variant(stem ?? id, file));
			return { variants, name: single ? variants[0].name : names(id, variants) };
		} catch (error) {
			return { problem: (error as Error).message };
		}
	}, [added, id]);
	const ready = 'variants' in result && tested && rights && !!token && !sending;

	useEffect(() => {
		if (STATIC) return;
		const render = () => {
			if (!widget.current || widgetId.current) return;
			widgetId.current = turnstile()!.render(widget.current, {
				sitekey: SITE_KEY,
				theme: document.documentElement.classList.contains('dark') ? 'dark' : 'light',
				callback: (value: string) => setToken(value),
				'expired-callback': () => setToken(''),
				'error-callback': () => setToken('')
			});
		};
		if (turnstile()) return render();
		const script = document.createElement('script');
		script.src = 'https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit';
		script.async = true;
		script.onload = render;
		script.onerror = () => setWidgetBroken(true);
		document.head.append(script);
	}, []);

	/** Adds a file, numbering its name when another file has it already. */
	function add(list: Added[], stem: string, source: string, text: string): Added[] {
		let unique = stem;
		for (let n = 2; list.some((file) => file.stem === unique); n++) unique = `${stem}-${n}`;
		return [...list, { stem: unique, source, text }];
	}

	/** Adds dropped or picked files, each under its own file name. */
	async function take(files: FileList | null | undefined) {
		let next = added;
		for (const file of files ?? []) {
			if (next.length >= VARIANT_LIMIT) break;
			next = add(next, slug(file.name.replace(/\.json$/i, '')) || 'theme', file.name, await file.text());
		}
		setAdded(next);
		setOutcome(null);
	}

	/** Adds the pasted text, named after the theme it holds. */
	function addPasted() {
		let stem = 'theme';
		try {
			stem = slug(read(pasted, fail).name) || stem;
		} catch {}
		setAdded(add(added, stem, 'Pasted', pasted));
		setOutcome(null);
		setPasted('');
		setPasting(false);
	}

	async function send(event: React.FormEvent) {
		event.preventDefault();
		if (!ready) return;
		setSending(true);
		setFailure('');
		try {
			const single = added.length === 1;
			const res = await fetch('/api/themes/submit', {
				method: 'POST',
				headers: { 'content-type': 'application/json' },
				body: JSON.stringify({
					id,
					files: added.map((file) => ({ name: single ? null : file.stem, text: file.text })),
					github: github.trim() || undefined,
					tested,
					rights,
					token
				})
			});
			const body = await res.json().catch(() => ({}));
			if (res.ok) setOutcome(body);
			else setFailure(body.error ?? 'The submission did not go through. Try again later.');
		} catch {
			setFailure('The submission did not go through. Check your connection and try again.');
		} finally {
			setSending(false);
			setToken('');
			if (widgetId.current) turnstile()?.reset(widgetId.current);
		}
	}

	function restart() {
		setAdded([]);
		setTyped(null);
		setOutcome(null);
		setTested(false);
		setRights(false);
	}

	const problem = 'problem' in result ? result.problem : '';

	return (
		<SiteLayout>
			<main className="page">
				<h1 className="page-title">Submit a theme</h1>
				<p className="page-lede mb-12">
					Send your theme to the <a className="text-fd-foreground underline underline-offset-4" href="/themes">community gallery</a> as a pull request.
				</p>

				{STATIC ? (
					<p className="max-w-xl text-fd-muted-foreground">
						Sending a theme from this page is off for now.{' '}
						<a className="text-fd-foreground underline underline-offset-4" href={manual}>Open the pull request on GitHub</a> instead; the template there lists what to include.
					</p>
				) : outcome && 'url' in outcome ? (
					<div className="flex max-w-xl flex-col gap-4 rounded-xl bg-fd-card p-6">
						<h2 className="heading">Pull request opened</h2>
						<div className="flex items-center gap-3">
							<a className="btn" href={outcome.url}>View on GitHub</a>
							<button className="btn-quiet" type="button" onClick={restart}>Submit another</button>
						</div>
					</div>
				) : (
					<form className="grid items-start gap-12 md:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)]" onSubmit={send}>
						<div className="flex max-w-xl flex-col gap-6">
							<fieldset className="flex flex-col gap-2.5">
								<legend className={label}>Theme files</legend>
								<label
									className={`relative flex min-h-28 cursor-pointer items-center justify-center gap-2.5 rounded-xl p-4 text-fd-muted-foreground transition-colors focus-within:ring-2 focus-within:ring-fd-ring hover:bg-fd-accent ${dragging ? 'bg-fd-accent' : 'bg-fd-secondary'}`}
									onDragOver={(e) => {
										e.preventDefault();
										setDragging(true);
									}}
									onDragLeave={() => setDragging(false)}
									onDrop={(e) => {
										e.preventDefault();
										setDragging(false);
										take(e.dataTransfer.files);
									}}
								>
									<span>
										Drop <code>.json</code> files here or <u className="text-fd-foreground underline-offset-4">choose them</u>
									</span>
									<input
										type="file"
										accept=".json,application/json"
										multiple
										className="absolute inset-0 cursor-pointer opacity-0"
										onChange={(e) => {
											take(e.currentTarget.files);
											e.currentTarget.value = '';
										}}
									/>
								</label>

								{added.length > 0 && (
									<ul className="m-0 flex list-none flex-col gap-1 p-0">
										{added.map((file, index) => (
											<li key={file.stem} className="small flex items-center gap-3 rounded-lg bg-fd-secondary py-2 pr-2 pl-3">
												<code className="min-w-0 flex-1 truncate">
													{added.length === 1 ? `${id || 'theme'}.json` : `${id || 'theme'}/${file.stem}.json`}
												</code>
												<span className="max-w-[40%] truncate text-fd-muted-foreground">{file.source}</span>
												<button
													type="button"
													aria-label={`Remove ${file.source}`}
													className="rounded-md px-2 py-0.5 text-fd-muted-foreground hover:bg-fd-secondary hover:text-fd-foreground"
													onClick={() => setAdded(added.filter((_, i) => i !== index))}
												>
													Remove
												</button>
											</li>
										))}
									</ul>
								)}

								{pasting ? (
									<>
										<textarea
											value={pasted}
											onChange={(e) => setPasted(e.target.value)}
											rows={10}
											spellCheck={false}
											placeholder={'{\n\t"name": "My theme",\n\t"author": "Your name",\n\t"version": 1,\n\t"theme": { … }\n}'}
											className="w-full resize-y rounded-lg bg-fd-secondary px-3 py-2.5 font-mono text-[13px] leading-normal outline-none focus-visible:ring-2 focus-visible:ring-fd-ring"
										/>
										<div className="flex items-center gap-3">
											<button className="btn-quiet h-8" type="button" disabled={!pasted.trim()} onClick={addPasted}>Add</button>
											<button className="btn-quiet h-8" type="button" onClick={() => setPasting(false)}>Cancel</button>
										</div>
									</>
								) : (
									added.length < VARIANT_LIMIT && (
										<button type="button" className="self-start text-[13px] text-fd-muted-foreground underline underline-offset-4 hover:text-fd-foreground" onClick={() => setPasting(true)}>
											Paste a file instead
										</button>
									)
								)}
							</fieldset>

							<label className="flex flex-col">
								<span className={label}>Theme id</span>
								<input className={field} value={id} onChange={(e) => setTyped(e.target.value)} placeholder="night-owl" spellCheck={false} autoComplete="off" />
							</label>

							<label className="flex flex-col">
								<span className={label}>GitHub username <span className="ml-1.5 font-normal text-fd-muted-foreground">optional</span></span>
								<input className={field} value={github} onChange={(e) => setGithub(e.target.value)} placeholder="octocat" spellCheck={false} autoComplete="off" />
								<span className="mt-2 text-[13px] text-fd-muted-foreground">Links the author names to your GitHub profile in the gallery.</span>
							</label>

							<fieldset className="flex flex-col gap-2.5 text-sm leading-normal text-fd-muted-foreground">
								<label className="flex cursor-pointer items-start gap-2.5">
									<input type="checkbox" className="mt-1 size-4 accent-fd-primary" checked={tested} onChange={(e) => setTested(e.target.checked)} />
									I installed the theme in Maple and text stays readable on every screen I opened. Unreadable themes WILL be rejected.
								</label>
								<label className="flex cursor-pointer items-start gap-2.5">
									<input type="checkbox" className="mt-1 size-4 accent-fd-primary" checked={rights} onChange={(e) => setRights(e.target.checked)} />
									I made this theme, or I have the right to share it.
								</label>
							</fieldset>

							<div ref={widget} className="empty:hidden" />
							{widgetBroken && (
								<p className="text-[13px] text-red-500">
									The spam check did not load. Allow challenges.cloudflare.com, or <a className="underline underline-offset-4" href={manual}>open the pull request on GitHub</a> instead.
								</p>
							)}
							{problem && <p className="text-[13px] leading-normal text-red-500">{problem}</p>}
							{failure && <p className="text-[13px] leading-normal text-red-500">{failure}</p>}

							<div>
								<button className="btn" type="submit" disabled={!ready}>
									{sending ? 'Opening…' : 'Open pull request'}
								</button>
							</div>
						</div>

						<aside className="order-first flex flex-col md:sticky md:top-24 md:order-none">
							{'variants' in result ? (
								<Preview variants={result.variants} shown={Math.min(shown, result.variants.length - 1)} onShow={setShown} />
							) : (
								<div>
									<div className="opacity-45">
										<ThemeWindow colors={mapleDark.colors} fit />
									</div>
									<p className="small mt-3 text-fd-muted-foreground">Drop a file to see it here.</p>
								</div>
							)}

							{outcome && 'dry' in outcome && (
								<div className="mt-5 flex flex-col gap-2.5 text-[13px] leading-normal text-fd-muted-foreground">
									<p>Dry run, nothing was filed. Branch <code>{outcome.branch}</code>.</p>
									<h3 className="text-sm text-fd-foreground">{outcome.title}</h3>
									{Object.entries(outcome.files).map(([path, text]) => (
										<details key={path}>
											<summary className="cursor-pointer"><code>{path}</code></summary>
											<ScrollArea className="mt-2 rounded-lg bg-fd-secondary" viewportClassName="max-h-80" viewportProps={{ tabIndex: 0 }}><pre className="whitespace-pre-wrap break-all p-2.5 text-xs">{text}</pre></ScrollArea>
										</details>
									))}
									<details open>
										<summary className="cursor-pointer">Description</summary>
										<ScrollArea className="mt-2 rounded-lg bg-fd-secondary" viewportClassName="max-h-80" viewportProps={{ tabIndex: 0 }}><pre className="whitespace-pre-wrap break-all p-2.5 text-xs">{outcome.body}</pre></ScrollArea>
									</details>
								</div>
							)}
						</aside>
					</form>
				)}

				<p className={`mt-12 text-[13px] text-fd-muted-foreground ${STATIC ? 'hidden' : ''}`}>
					Prefer GitHub? <a className="text-fd-foreground underline underline-offset-4" href={manual}>Open the pull request yourself.</a>
				</p>
			</main>
		</SiteLayout>
	);
}

/** Maple's own dark theme, shown faded until a file is read. */
const mapleDark = variant('maple-dark', { name: 'Maple dark', author: 'Maple', version: 1, theme: {} });

/** The dropped theme in the Maple window, with one chip per variant to switch between them. */
function Preview({ variants, shown, onShow }: { variants: ThemeVariant[]; shown: number; onShow: (index: number) => void }) {
	return (
		<div className="flex flex-col gap-3">
			<ThemeWindow colors={variants[shown].colors} fit />
			{variants.length > 1 && (
				<div className="flex flex-wrap gap-2" role="group" aria-label="Variant shown">
					{variants.map((v, i) => (
						<button
							key={v.id}
							type="button"
							aria-pressed={i === shown}
							onClick={() => onShow(i)}
							className={i === shown ? 'btn' : 'btn-quiet'}
						>
							{v.name}
						</button>
					))}
				</div>
			)}
		</div>
	);
}
