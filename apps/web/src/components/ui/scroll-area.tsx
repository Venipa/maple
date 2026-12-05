import * as Radix from '@radix-ui/react-scroll-area';
import type { ComponentProps, ReactNode, Ref } from 'react';

/** Which ways the box may scroll. */
type Axis = 'vertical' | 'horizontal' | 'both';

/**
 * Every box on the site that can overflow scrolls through this, never through a bare `overflow-auto`, so the
 * bar is Maple's own on every system: a 6px pill 4px from the edge, no rail, hidden at rest, shown while you
 * point at the box or scroll it and for 2 seconds after (the desktop app's `ui/src/scrollbar.rs`). A bar is
 * only there when the box overflows that way.
 * `viewportClassName` sizes the scrolling part (a max height goes there); `className` styles the frame.
 */
export function ScrollArea({
	axis = 'vertical',
	className = '',
	viewportClassName = '',
	viewportRef,
	viewportProps,
	children
}: {
	axis?: Axis;
	className?: string;
	viewportClassName?: string;
	viewportRef?: Ref<HTMLDivElement>;
	viewportProps?: ComponentProps<'div'>;
	children: ReactNode;
}) {
	return (
		<Radix.Root type="auto" className={`relative overflow-hidden ${className}`}>
			<Radix.Viewport
				ref={viewportRef}
				{...viewportProps}
				onScroll={(event) => {
					wake(event.currentTarget.parentElement);
					viewportProps?.onScroll?.(event);
				}}
				className={`size-full rounded-[inherit] ${viewportClassName}`}
			>
				{children}
			</Radix.Viewport>
			{axis !== 'horizontal' && <ScrollBar orientation="vertical" />}
			{axis !== 'vertical' && <ScrollBar orientation="horizontal" />}
			<Radix.Corner />
		</Radix.Root>
	);
}

const timers = new WeakMap<Element, number>();

/** Shows the area's bars while it scrolls and for 2 seconds after, as the app's bar lingers. */
function wake(root: Element | null) {
	if (!root) return;
	root.setAttribute('data-awake', '');
	clearTimeout(timers.get(root));
	timers.set(
		root,
		window.setTimeout(() => root.removeAttribute('data-awake'), 2000)
	);
}

/** One of the area's bars; the styling lives in app.css under `.maple-scrollbar`, shared with Fumadocs' own areas. */
export function ScrollBar({ orientation }: { orientation: 'vertical' | 'horizontal' }) {
	return (
		<Radix.Scrollbar orientation={orientation} className="maple-scrollbar">
			<Radix.Thumb className="maple-scrollbar-thumb" />
		</Radix.Scrollbar>
	);
}
