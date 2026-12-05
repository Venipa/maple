import { Fragment } from 'react';

/** A path through Maple's menus, in order with a chevron between the steps. */
export function MenuPath({ steps }: { steps: string[] }) {
	return (
		<strong className="font-semibold">
			{steps.map((step, i) => (
				<Fragment key={step}>
					{i > 0 && <svg aria-label="then" role="img" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" className="mx-1 inline size-3 text-fd-muted-foreground"><path d="M9 6l6 6-6 6" /></svg>}
					<span className="whitespace-nowrap">{step}</span>
				</Fragment>
			))}
		</strong>
	);
}

/** A label drawn like one of Maple's buttons, so prose can point at it. It does nothing when clicked. */
export function AppButton({ children }: { children: React.ReactNode }) {
	return (
		<span className="inline-flex h-[26px] items-center whitespace-nowrap rounded-[10px] border border-fd-border px-2 align-middle text-xs leading-none">
			{children}
		</span>
	);
}
