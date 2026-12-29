import '@/components/landing/landing.css';
import { Scenes } from '@/components/landing/Scenes';
import { Download } from '@/components/landing/Download';
import { Hero } from '@/components/landing/Hero';
import { run } from '@/components/landing/timeline';
import { SiteFooter } from '@/components/site';
import { baseOptions } from '@/lib/layout.shared';
import { useDownload, type DownloadState } from '@/lib/releases-hook';
import { Link } from '@tanstack/react-router';
import { HomeLayout } from 'fumadocs-ui/layouts/home';
import { useLayoutEffect, useRef } from 'react';

const answers = [
	['Is it free?', 'Yes, GPL-3.0-or-later.'],
	['Do I need an account?', 'No, guest mode or only your files work too.'],
	['Does it need Premium?', 'Only for higher audio quality and downloads.'],
	['Can it rip music?', 'No, it is a player.']
];

// the same element every time, so the download's answer from GitHub does not render the windows again
const scenes = <Scenes />;

export function Landing({ initial }: { initial?: DownloadState }) {
	const download = useDownload(initial);
	const root = useRef<HTMLElement>(null);
	useLayoutEffect(() => (root.current ? run(root.current) : undefined), []);

	return (
		<HomeLayout {...baseOptions(download.href)}>
			<main className="mw" ref={root}>
				<div className="mw-track">
					<div className="mw-stage">
						<div className="mw-frame" aria-hidden="true" />
						<Hero download={download} />
						{scenes}
					</div>
				</div>
				<section className="mw-plain mw-faq" aria-labelledby="questions" data-ground="#0a0a0a">
					<div>
						<h2 id="questions" className="heading">
							Questions
						</h2>
						<p>
							<Link to="/faq">More answers in the FAQ</Link>
						</p>
					</div>
					<dl>
						{answers.map(([question, answer]) => (
							<div key={question}>
								<dt className="heading">{question}</dt>
								<dd>{answer}</dd>
							</div>
						))}
					</dl>
				</section>
				<Download download={download} />
			</main>
			<SiteFooter />
		</HomeLayout>
	);
}
