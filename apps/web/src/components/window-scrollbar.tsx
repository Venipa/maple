import { useEffect, useRef } from 'react';

const INSET = 4;
const MIN_THUMB = 24;
const LINGER = 2000;

/**
 * The page's own scrollbar, drawn as Maple's bar (the same look as `ui/scroll-area.tsx`): the native one is
 * hidden in app.css and this overlay follows the window's real scroll, so anchors, `scrollY` and scroll-driven
 * effects keep working. Wakes while the page scrolls and for 2 seconds after, and under the pointer; the
 * thumb drags and a click on the track jumps there. Keyboard and wheel scrolling stay the browser's own.
 */
export function WindowScrollbar() {
	const track = useRef<HTMLDivElement>(null);
	const thumb = useRef<HTMLDivElement>(null);

	useEffect(() => {
		const bar = track.current;
		const knob = thumb.current;
		if (!bar || !knob) return;
		const root = document.documentElement;
		let frame = 0;
		let timer = 0;
		let size = 0;
		let travel = 0;

		const measure = () => {
			frame = 0;
			const view = innerHeight;
			const content = root.scrollHeight;
			const room = bar.clientHeight - INSET * 2;
			bar.toggleAttribute('data-none', content <= view + 1);
			size = Math.max(MIN_THUMB, (room * view) / content);
			travel = room - size;
			const share = content > view ? scrollY / (content - view) : 0;
			knob.style.height = `${size}px`;
			knob.style.transform = `translateY(${INSET + travel * Math.min(1, Math.max(0, share))}px)`;
		};
		const queue = () => {
			if (!frame) frame = requestAnimationFrame(measure);
		};
		const wake = () => {
			bar.setAttribute('data-awake', '');
			clearTimeout(timer);
			timer = window.setTimeout(() => bar.removeAttribute('data-awake'), LINGER);
		};
		const onScroll = () => {
			queue();
			wake();
		};
		/** Scrolls so the thumb's centre sits `center` px below the top of the track. */
		const goTo = (center: number) => {
			const share = travel > 0 ? Math.min(1, Math.max(0, (center - INSET - size / 2) / travel)) : 0;
			scrollTo({ top: share * (root.scrollHeight - innerHeight) });
		};

		// Where in the thumb the pointer holds it, so a drag keeps that point under the pointer. A press on the
		// track holds the thumb by its middle, which jumps the thumb's centre there.
		let hold: number | null = null;
		const follow = (clientY: number) => goTo(clientY - bar.getBoundingClientRect().top - (hold ?? 0) + size / 2);
		const onDown = (event: PointerEvent) => {
			if (event.button !== 0) return;
			event.preventDefault();
			hold = event.target === knob ? event.clientY - knob.getBoundingClientRect().top : size / 2;
			follow(event.clientY);
			bar.setPointerCapture(event.pointerId);
			bar.setAttribute('data-dragging', '');
		};
		const onMove = (event: PointerEvent) => {
			if (hold !== null) follow(event.clientY);
		};
		const onUp = (event: PointerEvent) => {
			hold = null;
			bar.removeAttribute('data-dragging');
			if (bar.hasPointerCapture(event.pointerId)) bar.releasePointerCapture(event.pointerId);
		};

		const resize = new ResizeObserver(queue);
		resize.observe(root);
		resize.observe(document.body);
		resize.observe(bar);
		measure();
		addEventListener('scroll', onScroll, { passive: true });
		addEventListener('resize', queue);
		bar.addEventListener('pointerdown', onDown);
		bar.addEventListener('pointermove', onMove);
		bar.addEventListener('pointerup', onUp);
		bar.addEventListener('pointercancel', onUp);
		return () => {
			resize.disconnect();
			cancelAnimationFrame(frame);
			clearTimeout(timer);
			removeEventListener('scroll', onScroll);
			removeEventListener('resize', queue);
			bar.removeEventListener('pointerdown', onDown);
			bar.removeEventListener('pointermove', onMove);
			bar.removeEventListener('pointerup', onUp);
			bar.removeEventListener('pointercancel', onUp);
		};
	}, []);

	return (
		<div ref={track} className="window-scrollbar" aria-hidden="true">
			<div ref={thumb} className="window-scrollbar-thumb" />
		</div>
	);
}
