import { githubProfile } from '@/lib/theme-submitter';
import type { ThemeVariant } from '@/lib/data/themes';
import { useState, type ReactNode } from 'react';
import { ThemeMiniature } from './theme-miniature';

export const button =
	'inline-flex h-9 items-center justify-center gap-1.5 rounded-lg border px-3.5 text-sm font-medium transition-colors disabled:pointer-events-none disabled:opacity-40';
export const primary = `${button} border-transparent bg-fd-primary text-fd-primary-foreground hover:opacity-90`;
export const secondary = `${button} border-fd-border bg-fd-secondary hover:bg-fd-accent`;

/** The page colour at the top left and the accent at the bottom right, a hard split rather than a blend. */
export function Swatch({ variant, size = 14 }: { variant: ThemeVariant; size?: number }) {
	return (
		<span
			className="block rounded-full inset-ring inset-ring-fd-foreground/20"
			style={{ width: size, height: size, background: `linear-gradient(135deg, ${variant.colors.background} 50%, ${variant.colors.primary} 50%)` }}
		/>
	);
}

/**
 * A community theme's card: the miniature, the name with a dot per variant that previews it on
 * hover, and the authors. With `onPreview` the miniature opens the variant it shows.
 */
export function ThemeCard({
	name,
	authors,
	github,
	variants,
	meta,
	actions,
	onPreview
}: {
	name: string;
	authors: string[];
	github?: string;
	variants: ThemeVariant[];
	meta?: ReactNode;
	actions?: ReactNode;
	onPreview?: (variant: string) => void;
}) {
	const [hovered, setHovered] = useState<string | null>(null);
	const shown = variants.find((v) => v.id === hovered) ?? variants[0];
	const profile = githubProfile(github);
	const credit = authors.length < 2 ? authors.join('') : `${authors.slice(0, -1).join(', ')} and ${authors.at(-1)}`;
	const mini = (
		<div className="overflow-hidden rounded-lg">
			<ThemeMiniature colors={shown.colors} />
		</div>
	);

	return (
		<li className="flex list-none flex-col overflow-hidden rounded-xl border border-fd-border bg-fd-card">
			<div className="border-b border-fd-border p-4">
				{onPreview ? (
					<button type="button" aria-label={`Preview ${name} in Maple`} onClick={() => onPreview(shown.id)} className="block w-full cursor-default border-0 bg-transparent p-0 [@media(hover:hover)_and_(pointer:fine)_and_(min-width:900px)]:cursor-zoom-in">
						{mini}
					</button>
				) : (
					mini
				)}
			</div>
			<div className="flex flex-1 flex-col gap-3.5 p-4">
				<div className="flex min-w-0 flex-col gap-1">
					<div className="flex min-w-0 items-center gap-3">
						<h2 className="min-w-0 flex-1 truncate text-[15px] font-semibold">{name}</h2>
						{variants.length > 1 && (
							<ul aria-label="Variants" className="-mx-0.5 flex flex-none" onPointerLeave={() => setHovered(null)}>
								{variants.map((v) => (
									<li key={v.id} aria-label={v.name} className="flex list-none p-0.5" onPointerEnter={() => setHovered(v.id)}>
										<Swatch variant={v} />
									</li>
								))}
							</ul>
						)}
					</div>
					<div className="flex min-w-0 items-center gap-3">
						<span className="min-w-0 flex-1 truncate text-[13px] text-fd-muted-foreground">
							by {profile ? <a href={profile} className="hover:text-fd-foreground hover:underline">{credit}</a> : credit}
						</span>
						{meta}
					</div>
				</div>
				{actions && <div className="mt-auto flex gap-2">{actions}</div>}
			</div>
		</li>
	);
}
