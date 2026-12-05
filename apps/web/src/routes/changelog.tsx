import { SiteLayout } from '@/components/site';
import { MenuPath } from '@/components/docs/menu-path';
import { parse, type Inline } from '@/lib/changelog';
import { repo } from '@/lib/data/links';
import { createFileRoute } from '@tanstack/react-router';
import source from '../../../desktop/CHANGELOG.md?raw';

export const Route = createFileRoute('/changelog')({
	head: () => ({ meta: [{ title: 'Changelog · Maple' }] }),
	component: Changelog
});

const releases = parse(source);
const long = new Intl.DateTimeFormat('en-US', { dateStyle: 'long', timeZone: 'UTC' });

/** The tint of each Keep a Changelog heading; headings not listed stay muted. */
const tints: Record<string, string> = {
	added: 'bg-emerald-500',
	changed: 'bg-sky-500',
	fixed: 'bg-amber-500',
	removed: 'bg-rose-500',
	deprecated: 'bg-rose-500'
};

function Line({ parts }: { parts: Inline[] }) {
	return parts.map((part, i) => {
		switch (part.kind) {
			case 'code':
				return <code key={i} className="rounded bg-fd-muted px-1 py-0.5 text-[0.85em]">{part.text}</code>;
			case 'strong':
				return <strong key={i}>{part.text}</strong>;
			case 'link':
				return <a key={i} href={part.href} className="underline underline-offset-4">{part.text}</a>;
			case 'path':
				return <MenuPath key={i} steps={part.steps} />;
			default:
				return part.text;
		}
	});
}

function Changelog() {
	return (
		<SiteLayout>
			<main className="mx-auto w-full max-w-4xl px-6 py-16">
				<h1 className="text-3xl font-semibold">What's new in Maple</h1>
				<p className="mt-2 text-fd-muted-foreground">Every release and what changed in it.</p>

				{releases.length ? (
					<div className="mt-12 flex flex-col">
						{releases.map((release, index) => (
							<article
								key={release.id}
								id={release.id}
								className="grid scroll-mt-20 gap-4 border-t border-fd-border py-8 first:border-t-0 md:grid-cols-[200px_minmax(0,1fr)] md:gap-10"
							>
								<div className="flex flex-wrap items-center gap-x-4 gap-y-1 md:sticky md:top-24 md:flex-col md:items-start md:self-start">
									<div className="flex items-center gap-2.5">
										<a href={`#${release.id}`} className="text-lg font-semibold">{release.version}</a>
										{index === 0 && release.tag && (
											<span className="rounded-full border border-fd-border px-2 py-0.5 text-xs text-fd-muted-foreground">Latest</span>
										)}
									</div>
									{release.date && (
										<time dateTime={release.date} className="text-sm text-fd-muted-foreground">
											{long.format(new Date(release.date))}
										</time>
									)}
									{(release.tag || release.compare) && (
										<div className="flex gap-3.5 text-sm text-fd-muted-foreground">
											{release.tag && <a href={release.tag} className="hover:text-fd-foreground">Release</a>}
											{release.compare && <a href={release.compare} className="hover:text-fd-foreground">Diff</a>}
										</div>
									)}
								</div>

								<div className="flex min-w-0 flex-col gap-7">
									{release.intro.map((p, i) => (
										<p key={i}><Line parts={p} /></p>
									))}
									{release.groups.map((group) => (
										<div key={group.title} className="flex flex-col gap-3">
											<h2 className="flex items-center gap-2.5 text-base font-semibold">
												<span className={`size-2 rounded-full ${tints[group.title.toLowerCase()] ?? 'bg-fd-muted-foreground'}`} />
												{group.title}
											</h2>
											<ul className="flex list-disc flex-col gap-2 pl-5 text-[15px] leading-relaxed marker:text-fd-muted-foreground">
												{group.items.map((item, i) => (
													<li key={i}><Line parts={item} /></li>
												))}
											</ul>
										</div>
									))}
								</div>
							</article>
						))}
					</div>
				) : (
					<p className="mt-12 text-fd-muted-foreground">
						The changelog couldn't be loaded. Read it on <a className="underline" href={`${repo}/blob/master/apps/desktop/CHANGELOG.md`}>GitHub</a> instead.
					</p>
				)}
			</main>
		</SiteLayout>
	);
}
