import type { CommunityTheme } from '@/lib/data/themes';
import { useEffect, useRef } from 'react';
import { secondary, Swatch } from './theme-card';
import { ThemeWindow } from './theme-window';

/** A community theme painted over a stand-in Maple window in a modal, with a picker under it when the theme has variants. */
export function ThemePreview({
	theme,
	onChange,
	onClose
}: {
	theme: { family: CommunityTheme; variant: string };
	onChange: (variant: string) => void;
	onClose: () => void;
}) {
	const dialog = useRef<HTMLDialogElement>(null);
	const { family } = theme;
	const chosen = family.variants.find((v) => v.id === theme.variant) ?? family.variants[0];

	useEffect(() => {
		if (!dialog.current?.open) dialog.current?.showModal();
	}, []);

	return (
		<dialog
			ref={dialog}
			aria-label={`${family.name} in Maple`}
			onClose={onClose}
			onClick={(e) => e.target === dialog.current && dialog.current?.close()}
			className="m-auto w-[min(900px,calc(100vw-64px))] max-w-none overflow-visible bg-transparent p-0 text-fd-foreground backdrop:bg-black/60"
		>
			<div className="overflow-hidden rounded-xl border border-fd-border">
				<ThemeWindow colors={chosen.colors} />
			</div>
			<div className="mt-3.5 flex items-center gap-4 rounded-xl border border-fd-border bg-fd-card p-2.5 pl-4">
				<div className="mr-auto flex min-w-0 flex-col">
					<span className="truncate text-sm font-semibold">{family.name}</span>
					<span className="truncate text-xs text-fd-muted-foreground">by {family.authors.join(', ')}</span>
				</div>
				{family.variants.length > 1 && (
					<div role="radiogroup" aria-label="Variants" className="flex flex-wrap justify-center gap-1.5">
						{family.variants.map((v) => (
							<button
								key={v.id}
								type="button"
								role="radio"
								aria-checked={v.id === chosen.id}
								onClick={() => onChange(v.id)}
								className="flex h-8 items-center gap-2 rounded-full border border-fd-border pr-3 pl-2 text-[13px] text-fd-muted-foreground hover:bg-fd-secondary hover:text-fd-foreground aria-checked:border-fd-foreground aria-checked:text-fd-foreground"
							>
								<Swatch variant={v} size={16} />
								{v.name}
							</button>
						))}
					</div>
				)}
				<button type="button" className={`${secondary} h-8 flex-none`} onClick={() => dialog.current?.close()}>
					Close
				</button>
			</div>
		</dialog>
	);
}
