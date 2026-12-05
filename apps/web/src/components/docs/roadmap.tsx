import { repo } from '@/lib/data/links';
import { areas } from '@/lib/data/roadmap';
import { useEffect, useState } from 'react';

const API = 'https://api.github.com/repos/Venipa/maple/issues';

/** Whether issue or pull request `number` is finished. A failed request counts as not finished. */
async function finished(number: number): Promise<boolean> {
	try {
		const res = await fetch(`${API}/${number}`, { headers: { accept: 'application/vnd.github+json' } });
		if (!res.ok) return false;
		const item = await res.json();
		return item.pull_request ? item.pull_request.merged_at != null : item.state_reason === 'completed';
	} catch {
		return false;
	}
}

/** The roadmap areas; a line is crossed out once its issue closed as completed or its pull request merged. */
export function Roadmap() {
	const [done, setDone] = useState<Set<number>>(new Set());

	useEffect(() => {
		const numbers = areas.flatMap((a) => a.entries.flatMap((e) => e.issue ?? e.pull ?? []));
		Promise.all(numbers.map(finished)).then((states) => setDone(new Set(numbers.filter((_, i) => states[i]))));
	}, []);

	return (
		<>
			{areas.map((area) => (
				<section key={area.id}>
					<h2 id={area.id}>{area.title}</h2>
					<ul>
						{area.entries.map((entry) => {
							const n = entry.issue ?? entry.pull;
							const shipped = n != null && done.has(n);
							return (
								<li key={entry.text} className={shipped ? 'text-fd-muted-foreground' : undefined}>
									{shipped ? <s>{entry.text}</s> : entry.text}
									{n != null && (
										<a className="ml-2 text-xs" href={`${repo}/${entry.issue ? 'issues' : 'pull'}/${n}`}>
											#{n}
										</a>
									)}
								</li>
							);
						})}
					</ul>
				</section>
			))}
		</>
	);
}
