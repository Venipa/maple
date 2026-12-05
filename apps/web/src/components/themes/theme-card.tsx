import { githubProfile } from '@/lib/theme-submitter';
import type { ThemeVariant } from '@/lib/data/themes';
import { useState, type ReactNode } from 'react';
import { ThemeMiniature } from './theme-miniature';
import { ThemeWindow } from './theme-window';

export const button =
	'inline-flex h-9 items-center justify-center gap-1.5 rounded-lg border px-3.5 text-sm font-medium transition-colors disabled:pointer-events-none disabled:opacity-40';
export const primary = `${button} border-transparent bg-fd-primary text-fd-primary-foreground hover:opacity-90`;
export const secondary = `${button} border-transparent bg-fd-accent hover:opacity-90`;

/** The page colour at the top left and the accent at the bottom right, a hard split rather than a blend. */
export function Swatch({ variant, size = 14 }: { variant: ThemeVariant; size?: number }) {
	return (
		<svg viewBox="0 0 14 14" width={size} height={size} aria-hidden="true" className="block text-fd-foreground">
			<circle cx="7" cy="7" r="7" fill={variant.colors.background} />
			<path d="M11.95 2.05A7 7 0 1 1 2.05 11.95Z" fill={variant.colors.primary} />
			<circle cx="7" cy="7" r="6.5" fill="none" stroke="currentColor" strokeOpacity="0.2" />
		</svg>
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
		<li className="flex list-none flex-col overflow-hidden rounded-xl bg-fd-card">
			<div className="p-4 pb-0">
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
						<h2 className="min-w-0 flex-1 truncate font-semibold">{name}</h2>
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
						<span className="small min-w-0 flex-1 truncate text-fd-muted-foreground">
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

/**
 * A gallery tile: the drawn Maple window in the theme's own colours, large, with the name, the author and
 * a dot per variant underneath. No box. The preview opens the dialog; `actions` also show over the window
 * on hover with a fine pointer and while the tile has keyboard focus.
 */
export function ThemeTile({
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
	onPreview: (variant: string) => void;
}) {
	const [hovered, setHovered] = useState<string | null>(null);
	const shown = variants.find((v) => v.id === hovered) ?? variants[0];
	const profile = githubProfile(github);
	const credit = authors.length < 2 ? authors.join('') : `${authors.slice(0, -1).join(', ')} and ${authors.at(-1)}`;

	return (
		<li className="tile rise flex list-none flex-col gap-3">
			<div className="relative">
				<button type="button" aria-label={`Preview ${name} in Maple`} onClick={() => onPreview(shown.id)} className="block w-full cursor-pointer overflow-hidden rounded-[14px] text-left border-0 bg-transparent p-0">
					<ThemeWindow colors={shown.colors} fit />
				</button>
				{actions && <div className="tile-actions">{actions}</div>}
			</div>
			<div className="flex min-w-0 flex-col gap-0.5">
				<div className="flex min-w-0 items-center gap-3">
					<h2 className="min-w-0 flex-1 truncate font-semibold">{name}</h2>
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
					<span className="small min-w-0 flex-1 truncate text-fd-muted-foreground">
						by {profile ? <a href={profile} className="hover:text-fd-foreground hover:underline">{credit}</a> : credit}
					</span>
					{meta}
				</div>
			</div>
		</li>
	);
}
