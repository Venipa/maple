import type { CSSProperties, ReactNode } from 'react';
import { Frame } from '@/components/app-mock/AppWindow';

/** A part of the drawn window, in the app's own pixels of 1422 by 768: left, top, width, height. */
export type Focus = [number, number, number, number];

export const GROUND = {
	black: '#0a0a0a',
	neutral: 'oklch(0.19 0 0)',
	blue: 'oklch(0.2 0.04 235)',
	amber: 'oklch(0.2 0.033 60)',
	ember: 'oklch(0.2 0.04 38)',
	green: 'oklch(0.2 0.033 160)',
	rose: 'oklch(0.2 0.042 15)'
} as const;

/** The songs on the covers, for the buttons; every other ground keeps the site's own. */
const SONG: Partial<Record<keyof typeof GROUND, string>> = { blue: '#7cc3e6', green: '#7fd1a0', rose: '#f28b9b' };

export type BeatProps = {
	id: string;
	/** How long the stage holds this beat, in screens of scroll. */
	len: number;
	/** Where the words sit on a wide screen: beside the window, above it, or beside a window that runs off the page. */
	side: 'start' | 'end' | 'over' | 'off';
	focus: Focus;
	/** The phone's own crop of the same window: the part that matters, not the whole window made small. */
	phone: Focus;
	/** Clip to the focus itself, so no half-cut neighbours show. */
	tight?: boolean;
	ground: keyof typeof GROUND;
	/** What the picture shows, for screen readers. */
	label: string;
	say: ReactNode;
	window: ReactNode;
	children?: ReactNode;
};

/**
 * One beat: words and the window in the state they talk about. Without script or motion it is a plain
 * section; on the held stage every beat lies on the others and timeline.ts plays from one to the next.
 */
export function Beat({ id, len, side, focus, phone, tight, ground, label, say, window, children }: BeatProps) {
	const [fx, fy, fw, fh] = focus;
	const [px, py, pw, ph] = phone;
	return (
		<section
			className="mw-beat"
			data-beat={id}
			data-len={len}
			data-side={side}
			data-focus={focus.join()}
			data-phone={phone.join()}
			data-tight={tight || undefined}
			data-ground={GROUND[ground]}
			data-song={SONG[ground]}
			style={{ '--ground': GROUND[ground], '--song': SONG[ground], '--fx': fx, '--fy': fy, '--fw': fw, '--fh': fh, '--pfx': px, '--pfy': py, '--pfw': pw, '--pfh': ph } as CSSProperties}
		>
			<div className="mw-say">{say}</div>
			<figure className="mw-shot">
				<Frame width={1422} label={label}>
					{window}
				</Frame>
			</figure>
			{children}
		</section>
	);
}
