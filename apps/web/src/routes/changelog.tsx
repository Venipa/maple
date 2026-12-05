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
			<main className="page">
				<h1 className="page-title">What's new in Maple</h1>
				<p className="page-lede">Every release and what changed in it.</p>

				{releases.length ? (
					<div className="page-body flex flex-col gap-(--gap-section)">
						{releases.map((release, index) => (
							<article
								key={release.id}
								id={release.id}
								className="grid scroll-mt-24 gap-5 md:grid-cols-[minmax(0,1fr)_minmax(0,2.4fr)] md:gap-(--gap-block)"
							>
								<div className="flex flex-wrap items-center gap-x-4 gap-y-1 md:sticky md:top-24 md:flex-col md:items-start md:self-start">
									<div className="flex items-center gap-2.5">
										<a href={`#${release.id}`} className="heading">{release.version}</a>
										{index === 0 && release.tag && (
											<span className="small text-fd-muted-foreground">Latest</span>
										)}
									</div>
									{release.date && (
										<time dateTime={release.date} className="small text-fd-muted-foreground">
											{long.format(new Date(release.date))}
										</time>
									)}
									{(release.tag || release.compare) && (
										<div className="small flex gap-4 text-fd-muted-foreground">
											{release.tag && <a href={release.tag} className="hover:text-fd-foreground">Release</a>}
											{release.compare && <a href={release.compare} className="hover:text-fd-foreground">Diff</a>}
										</div>
									)}
								</div>

								<div className="flex min-w-0 max-w-[46rem] flex-col gap-8">
									{release.intro.map((p, i) => (
										<p key={i}><Line parts={p} /></p>
									))}
									{release.groups.map((group) => (
										<div key={group.title} className="flex flex-col gap-3">
											<h2 className="flex items-center gap-2.5 font-semibold">
												<span className={`size-2 rounded-full ${tints[group.title.toLowerCase()] ?? 'bg-fd-muted-foreground'}`} />
												{group.title}
											</h2>
											<ul className="flex list-disc flex-col gap-2.5 pl-5 marker:text-fd-muted-foreground">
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
					<p className="page-body text-fd-muted-foreground">
						The changelog couldn't be loaded. Read it on <a className="underline" href={`${repo}/blob/master/apps/desktop/CHANGELOG.md`}>GitHub</a> instead.
					</p>
				)}
			</main>
		</SiteLayout>
	);
}
