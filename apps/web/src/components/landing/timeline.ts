/*
 * The landing's motion. The stage sticks while the page scrolls past it, and the scroll position is the clock:
 * every animation is a paused Web Animation over the whole stage, and its currentTime follows the page.
 * One unit of time is one screen of scroll.
 */

const EASE = 'cubic-bezier(0.65, 0, 0.35, 1)';
const OUT = 'cubic-bezier(0.22, 1, 0.36, 1)';
/** How long the camera and the words take from one beat to the next. */
const TURN = 0.45;

type Segment = { at: number; dur: number; from: string | number; to: string | number; ease: string };
type Frames = Record<string, string | number>;
type Targets = Element | ArrayLike<Element>;
type Tween = (targets: Targets, at: number, dur: number, from: Frames, to: Frames, ease?: string) => void;

/** Collects steps per element and property, then makes one animation of each, so no step can override another. */
function timeline(total: number) {
	const tracks = new Map<Element, Map<string, Segment[]>>();
	const tween: Tween = (targets, at, dur, from, to, ease = EASE) => {
		for (const element of targets instanceof Element ? [targets] : Array.from(targets)) {
			const properties = tracks.get(element) ?? new Map<string, Segment[]>();
			tracks.set(element, properties);
			for (const property in from) {
				const steps = properties.get(property) ?? [];
				properties.set(property, steps);
				steps.push({ at, dur, from: from[property], to: to[property], ease });
			}
		}
	};
	const build = () => {
		const animations: Animation[] = [];
		const clamp = (time: number) => Math.min(1, Math.max(0, time / total));
		for (const [element, properties] of tracks) {
			for (const [property, steps] of properties) {
				steps.sort((a, b) => a.at - b.at);
				const frames: Keyframe[] = [{ offset: 0, [property]: steps[0].from }];
				// steps that overlap must not throw: the browser wants offsets that never go back
				let last = 0;
				const offset = (time: number) => (last = Math.max(last, clamp(time)));
				steps.forEach((step, i) => {
					// held where the last step left it until this one starts
					if (i) frames.push({ offset: offset(step.at), [property]: steps[i - 1].to });
					frames.push({ offset: offset(step.at), [property]: step.from, easing: step.ease });
					frames.push({ offset: offset(step.at + step.dur), [property]: step.to });
				});
				frames.push({ offset: 1, [property]: steps[steps.length - 1].to });
				const animation = element.animate(frames, { duration: total * 1000, fill: 'both' });
				animation.pause();
				animations.push(animation);
			}
		}
		return animations;
	};
	return { tween, build };
}

type Box = { x: number; y: number; w: number; h: number };

/** Where the window goes so that `focus` fills `box`. `top` fills the width and runs off the lower edge. */
function camera(stage: HTMLElement, focus: number[], box: Box, top: boolean, tight: boolean) {
	const [fx, fy, fw, fh] = focus;
	const W = 1422;
	const H = 768;
	const s = top ? box.w / fw : Math.min(box.w / fw, box.h / fh);
	let x = box.x + (box.w - fw * s) / 2 - fx * s;
	let y = box.y + (box.h - fh * s) / 2 - fy * s;
	x = W * s >= box.w ? Math.min(box.x, Math.max(box.x + box.w - W * s, x)) : box.x + (box.w - W * s) / 2;
	if (top) y = box.y - fy * s;
	else y = H * s >= box.h ? Math.min(box.y, Math.max(box.y + box.h - H * s, y)) : box.y + (box.h - H * s) / 2;
	let l = Math.max(x, box.x);
	let t = Math.max(y, box.y);
	let r = Math.min(x + W * s, box.x + box.w);
	let b = Math.min(y + H * s, box.y + box.h);
	if (tight) {
		l = Math.max(l, x + fx * s);
		t = Math.max(t, y + fy * s);
		r = Math.min(r, x + (fx + fw) * s);
		b = Math.min(b, y + (fy + fh) * s);
	}
	return {
		transform: `translate(${x}px, ${y}px) scale(${s})`,
		clip: `inset(${t}px ${stage.clientWidth - r}px ${stage.clientHeight - b}px ${l}px round 8px)`,
		left: l,
		bottom: b,
		width: r - l
	};
}

/** What moves inside each beat. `at` is measured from the beat's own start; the markup already shows the end. */
function choreograph(tween: Tween, id: string, beat: HTMLElement, start: number) {
	const all = (selector: string) => beat.querySelectorAll<HTMLElement>(selector);
	const at = (time: number) => Math.max(0, start + time);
	const show = (selector: string, time: number, dur = 0.12, from: Frames = {}) =>
		tween(all(selector), at(time), dur, { opacity: 0, ...from }, { opacity: 1, ...(from.transform ? { transform: 'none' } : {}) }, OUT);
	const hide = (selector: string, time: number, dur = 0.1) => tween(all(selector), at(time), dur, { opacity: 1 }, { opacity: 0 });
	/** Songs of YouTube Music come from the left, files from the right. */
	const gather = (time: number) => {
		for (const [kind, x] of [['yt', -40], ['file', 40]] as const)
			all(`.am-songs .tr.${kind}`).forEach((row, i) =>
				tween(row, at(time + i * 0.05), 0.22, { opacity: 0, translate: `${x}% 0` }, { opacity: 1, translate: '0% 0' }, OUT)
			);
	};
	const pause = (time: number) => {
		hide('.p-pause', time, 0.01);
		tween(all('.p-pause'), 0, 0, { opacity: 0 }, { opacity: 1 });
		tween(all('.p-play'), at(time), 0.01, { opacity: 0 }, { opacity: 1 });
	};

	switch (id) {
		case 'library':
			gather(-0.3);
			break;
		case 'player':
			tween(all('.am-stage .cover'), at(-0.2), 0.4, { clipPath: 'inset(100% 0 0 0 round 10px)', translate: '0 40px' }, { clipPath: 'inset(0% 0 0 0 round 10px)', translate: '0 0px' }, OUT);
			all('.am-queue .am-q').forEach((row, i) => tween(row, at(-0.1 + i * 0.04), 0.18, { opacity: 0, translate: '0 24px' }, { opacity: 1, translate: '0 0px' }, OUT));
			// the boats drift while the song plays
			tween(all('.am-art .near'), at(-0.2), 0.9, { translate: '-22px 0' }, { translate: '0px 0' }, 'linear');
			break;
		case 'lyrics': {
			const lines = all('.am-lyrics .ln');
			const roll = all('.am-lyrics .roll');
			for (let line = 1; line <= 6; line++) {
				const time = at(-0.1 + (line - 1) * 0.09);
				tween(lines[line - 1], time, 0.08, { opacity: 1 }, { opacity: 0.32 });
				tween(lines[line], time, 0.08, { opacity: 0.32 }, { opacity: 1 });
				tween(roll, time, 0.08, { transform: `translateY(${-Math.max(0, line - 3) * 66}px)` }, { transform: `translateY(${-Math.max(0, line - 2) * 66}px)` });
			}
			all('.am-lyrics .cur i').forEach((word, i) => tween(word, at(0.44 + i * 0.04), 0.05, { opacity: 0.32 }, { opacity: 1 }, 'linear'));
			break;
		}
		case 'video': {
			const move = (selector: string, time: number, dur: number, from: Frames, to: Frames) => tween(all(selector), at(time), dur, from, to);
			move('.am-switch > i', -0.05, 0.16, { transform: 'translateX(0px)' }, { transform: 'translateX(82px)' });
			hide('.am-switch .s.lit', -0.05);
			show('.am-switch .v.lit', -0.02);
			move('.am-stage .cover', 0.08, 0.16, { clipPath: 'inset(0% 0 round 10px)', opacity: 1 }, { clipPath: 'inset(17% 0 round 10px)', opacity: 0 });
			show('.am-stage .movie', 0.17, 0.14, { transform: 'scale(0.94)' });
			move('.am-video .near', 0.2, 0.55, { translate: '-90px 0' }, { translate: '30px 0' });
			move('.am-video .far', 0.2, 0.55, { translate: '40px 0' }, { translate: '-25px 0' });
			move('.am-video .sun', 0.2, 0.55, { translate: '0 -18px' }, { translate: '0 52px' });
			move('.am-video .water', 0.2, 0.55, { translate: '30px 0' }, { translate: '-20px 0' });
			break;
		}
		case 'code':
			show('.am-over', -0.1, 0.18);
			all('.am-code i b').forEach((digit, i) => tween(digit, at(0.08 + i * 0.04), 0.05, { opacity: 0 }, { opacity: 1 }));
			break;
		case 'step':
			tween(all('.am-mem'), at(-0.2), 0.25, { transform: 'translateX(100%)' }, { transform: 'translateX(0%)' }, OUT);
			show('.am-mem .joined', 0.05, 0.14, { transform: 'translateX(40px)' });
			show('.am-toast', 0.08, 0.14, { transform: 'translateY(24px)' });
			show('.mw-friend', 0.02, 0.16);
			// the host seeks, then pauses: both players at once
			tween(all('.seek u'), at(0.24), 0.07, { transform: 'scaleX(0.44)' }, { transform: 'scaleX(0.71)' });
			hide('.clock .was', 0.26, 0.01);
			tween(all('.clock .was'), 0, 0, { opacity: 0 }, { opacity: 1 });
			tween(all('.clock .is'), at(0.26), 0.01, { opacity: 0 }, { opacity: 1 });
			pause(0.38);
			break;
		case 'themes': {
			all('.mw-skin').forEach((skin, i) =>
				tween(skin, at(-0.1 + i * 0.15), 0.12, { clipPath: 'inset(0 0 0 100%)' }, { clipPath: 'inset(0 0 0 0%)' })
			);
			all('.mw-files code').forEach((file, i, files) => {
				if (i) tween(file, at(-0.1 + i * 0.15), 0.06, { opacity: 0 }, { opacity: 1 });
				if (i < files.length - 1) tween(file, at(-0.1 + (i + 1) * 0.15), 0.06, { opacity: 1 }, { opacity: 0 });
			});
			break;
		}
		case 'mix': {
			gather(-0.3);
			// one file is dragged from the end to second place: the order is yours
			const list = all('.am-songs .tr');
			tween(list[1], at(0.24), 0.08, { transform: 'translateY(176px) scale(1)', backgroundColor: 'transparent' }, { transform: 'translateY(176px) scale(1.03)', backgroundColor: '#262626' });
			tween(list[1], at(0.34), 0.22, { transform: 'translateY(176px) scale(1.03)' }, { transform: 'translateY(0px) scale(1.03)' });
			tween(list[1], at(0.58), 0.08, { transform: 'translateY(0px) scale(1.03)', backgroundColor: '#262626' }, { transform: 'translateY(0px) scale(1)', backgroundColor: 'transparent' });
			[2, 3, 4, 5].forEach((i) => tween(list[i], at(0.36), 0.2, { transform: 'translateY(-44px)' }, { transform: 'translateY(0px)' }));
			// the numbers belong to the places, not to the songs, so they stay while the rows move
			tween(list[1].firstElementChild!, at(0.34), 0.22, { translate: '0 -176px' }, { translate: '0 0px' });
			[2, 3, 4, 5].forEach((i) => tween(list[i].firstElementChild!, at(0.36), 0.2, { translate: '0 44px' }, { translate: '0 0px' }));
			break;
		}
		case 'keep': {
			show('.am-over', -0.1, 0.12);
			for (const [toggle, time] of [['keep', 0.05], ['upload', 0.14]] as const) {
				tween(all(`[data-id="${toggle}"] i`), at(time), 0.07, { opacity: 0 }, { opacity: 1 });
				tween(all(`[data-id="${toggle}"] u`), at(time), 0.07, { transform: 'translateX(0%)' }, { transform: 'translateX(100%)' });
			}
			hide('.am-over', 0.27);
			show('.am-toast.sending', 0.3, 0.1, { transform: 'translateY(24px)' });
			all('.am-mark').forEach((mark, i) => {
				tween(mark.querySelector('.note')!, at(0.36 + i * 0.07), 0.06, { opacity: 1 }, { opacity: 0 });
				tween(mark.querySelector('.cloud')!, at(0.36 + i * 0.07), 0.06, { opacity: 0 }, { opacity: 1 });
			});
			tween(all('.am-toast.sending'), at(0.56), 0.05, { visibility: 'visible' }, { visibility: 'hidden' });
			show('.am-toast.done', 0.58, 0.1, { transform: 'translateY(24px)' });
			hide('.kind .was', 0.58);
			tween(all('.kind .was'), 0, 0, { opacity: 0 }, { opacity: 1 });
			show('.kind .is', 0.58);
			break;
		}
		case 'merge':
			show('.am-menu.first', -0.02, 0.08, { transform: 'translateY(-8px)' });
			show('.am-menu.sub', 0.08, 0.08, { transform: 'translateX(-8px)' });
			tween(all('.am-menu .pick'), at(0.18), 0.04, { backgroundColor: 'transparent' }, { backgroundColor: '#2e2e2e' });
			hide('.am-menu', 0.27, 0.06);
			show('.am-over', 0.26, 0.1);
			tween(all('.am-check em'), at(0.4), 0.05, { backgroundColor: '#262626', color: 'transparent' }, { backgroundColor: '#fafafa', color: '#171717' });
			tween(all('.am-btn.go'), at(0.48), 0.04, { scale: 1 }, { scale: 0.94 });
			tween(all('.am-btn.go'), at(0.52), 0.04, { scale: 0.94 }, { scale: 1 });
			break;
		case 'merged': {
			const incoming = Array.from(all('.am-songs .tr')).slice(6);
			incoming.forEach((row, i) => tween(row, at(-0.05 + i * 0.13), 0.14, { opacity: 0, translate: '-40% 0' }, { opacity: 1, translate: '0% 0' }, OUT));
			hide('.count .was', 0.36, 0.01);
			tween(all('.count .was'), 0, 0, { opacity: 0 }, { opacity: 1 });
			tween(all('.count .is'), at(0.36), 0.01, { opacity: 0 }, { opacity: 1 });
			// only now does Night drive leave the sidebar
			const pins = Array.from(all('.am-pin'));
			const gone = pins.findIndex((pin) => pin.dataset.pin === 'Night drive');
			tween(pins[gone], at(0.37), 0.06, { opacity: 1 }, { opacity: 0 });
			tween(pins.slice(gone + 1), at(0.43), 0.1, { transform: 'translateY(0px)' }, { transform: 'translateY(-56px)' });
			show('.am-toast', 0.42, 0.1, { transform: 'translateY(24px)' });
			break;
		}
		case 'native':
			tween(all('.am-eq .curve'), at(-0.05), 0.3, { transform: 'scaleY(0.04)' }, { transform: 'scaleY(1)' });
			all('.am-eq .tone s').forEach((slider, i) => tween(slider, at(-0.05 + i * 0.1), 0.25, { transform: 'translateX(50%)' }, { transform: `translateX(${slider.parentElement!.parentElement!.style.getPropertyValue('--at')})` }));
			break;
	}
}

/** Lays the beats onto the held stage. Returns where the scroll is in beats, and the way to take it all down. */
function hold(track: HTMLElement, changed: () => void) {
	const stage = track.querySelector<HTMLElement>('.mw-stage')!;
	const beats = Array.from(track.querySelectorAll<HTMLElement>('.mw-beat'));
	const shots = beats.map((beat) => beat.querySelector<HTMLElement>(':scope > .mw-shot')!);
	const starts: number[] = [];
	let total = 0;
	for (const beat of beats) {
		starts.push(total);
		total += Number(beat.dataset.len);
	}
	track.classList.add('is-live');
	track.style.setProperty('--len', String(total));

	let animations: Animation[] = [];
	let time = -1;
	let goal = 0;
	let frame = 0;
	let then = 0;
	let current = 0;
	let laid = '';

	const range = () => track.offsetHeight - stage.offsetHeight;
	const read = () => Math.min(total, Math.max(0, (-track.getBoundingClientRect().top / range()) * total));
	const paint = () => {
		for (const animation of animations) animation.currentTime = time * 1000;
		let next = 0;
		starts.forEach((start, i) => {
			if (time >= start - TURN / 2) next = i;
		});
		current = next;
		beats.forEach((beat, i) => {
			beat.classList.toggle('on', i === current);
			// only these windows are drawn: two beats are never further apart than one turn
			beat.classList.toggle('near', Math.abs(i - current) < 2);
		});
		changed();
	};
	// a mouse wheel moves in steps: the time follows the scroll closely and then stops asking for frames
	const tick = (now: number) => {
		frame = 0;
		time += (goal - time) * Math.min(1, (now - then) / 90);
		then = now;
		if (Math.abs(goal - time) < 0.002) time = goal;
		else frame = requestAnimationFrame(tick);
		paint();
	};
	const scrolled = () => {
		goal = read();
		if (frame) return;
		then = performance.now();
		frame = requestAnimationFrame(tick);
	};

	const build = () => {
		const phone = matchMedia('(max-width: 767px)').matches;
		const frameBox = track.querySelector<HTMLElement>('.mw-frame')!;
		const pad = parseFloat(getComputedStyle(frameBox).paddingInlineStart);
		const x = frameBox.offsetLeft + pad;
		const w = frameBox.clientWidth - 2 * pad;
		const head = frameBox.offsetTop;
		const height = stage.clientHeight;

		const cameras = beats.map((beat) => {
			const say = beat.querySelector<HTMLElement>(':scope > .mw-say')!;
			const side = beat.dataset.side!;
			const focus = beat.dataset[phone ? 'phone' : 'focus']!.split(',').map(Number);
			const friend = beat.querySelector<HTMLElement>(':scope > .mw-friend');
			// measured at its own width, not at the one the last layout gave it
			friend?.style.removeProperty('width');
			const room = friend ? friend.offsetHeight + 16 : 0;
			const under = say.offsetTop + say.offsetHeight;
			let box: Box;
			let top = false;
			if (phone && beat.dataset.beat !== 'hero') box = { x, y: head + 4, w, h: say.offsetTop - head - 20 - room };
			else if (phone || side === 'over') {
				box = { x, y: under + (phone ? 16 : 32), w, h: height - under - (phone ? 16 : 32) };
				top = true;
			} else if (side === 'off') {
				// 16px past the edge, so the window's round corners are off the page with it
				const left = x + say.offsetWidth + 64;
				box = { x: left, y: head + 24, w: stage.clientWidth - left + 16, h: height - head - 64 };
			} else {
				const taken = say.offsetWidth + 48;
				box = { x: side === 'start' ? x + taken : x, y: head + 8, w: w - taken, h: height - head - 32 - room };
			}
			// on a phone every beat is a crop, so nothing half cut shows around it
			const view = camera(stage, focus, box, top, phone || beat.dataset.tight !== undefined);
			if (friend) Object.assign(friend.style, { left: `${view.left}px`, top: `${view.bottom + 12}px`, width: `${view.width}px` });
			return view;
		});

		// a phone's address bar and a font that fits its fallback both end here: nothing moved, nothing to rebuild
		const layout = JSON.stringify(cameras);
		if (layout === laid) return;
		laid = layout;
		for (const animation of animations) animation.cancel();

		const { tween, build: make } = timeline(total);
		const boxes = shots.map((shot) => shot.firstElementChild!);
		beats.forEach((beat, i) => {
			const say = beat.querySelector(':scope > .mw-say')!;
			const start = starts[i];
			if (i) {
				const from = start - TURN;
				tween(boxes, from, TURN, { transform: cameras[i - 1].transform }, { transform: cameras[i].transform });
				tween(shots, from, TURN, { clipPath: cameras[i - 1].clip }, { clipPath: cameras[i].clip });
				// the new state fades in over the old one, which only then goes, so the window never blinks
				// kept short: the scroll can stop anywhere, and two states half over each other read as a mistake
				tween(shots[i], from + TURN * 0.45, TURN * 0.14, { opacity: 0, visibility: 'hidden' }, { opacity: 1, visibility: 'visible' }, 'linear');
				tween(shots[i - 1], from + TURN * 0.6, 0.01, { visibility: 'visible' }, { visibility: 'hidden' });
				tween(beats[i - 1].querySelector(':scope > .mw-say')!, from, TURN * 0.4, { opacity: 1, translate: '0 0px' }, { opacity: 0, translate: '0 -16px' });
				// late enough that the window has left the place of the words
				tween(say, from + TURN * 0.7, TURN * 0.3, { opacity: 0, translate: '0 24px' }, { opacity: 1, translate: '0 0px' }, OUT);
				const friend = beats[i - 1].querySelector(':scope > .mw-friend');
				if (friend) tween(friend, from, TURN * 0.3, { visibility: 'visible' }, { visibility: 'hidden' });
			}
			choreograph(tween, beat.dataset.beat!, beat, start);
		});
		animations = make();
		goal = time = read();
		paint();
	};

	const resized = () => {
		cancelAnimationFrame(frame);
		frame = requestAnimationFrame(() => {
			frame = 0;
			build();
			scrolled();
		});
	};
	// a link reached with the keyboard brings its beat on stage
	const focused = (event: FocusEvent) => {
		const i = beats.indexOf((event.target as Element).closest<HTMLElement>('.mw-beat')!);
		if (i >= 0 && i !== current) scrollTo({ top: track.getBoundingClientRect().top + scrollY + ((starts[i] + 0.05) / total) * range() });
	};

	build();
	addEventListener('scroll', scrolled, { passive: true });
	addEventListener('resize', resized);
	track.addEventListener('focusin', focused);
	let alive = true;
	document.fonts.ready.then(() => alive && resized());

	return {
		ground: () => beats[current],
		stop: () => {
			alive = false;
			cancelAnimationFrame(frame);
			for (const animation of animations) animation.cancel();
			removeEventListener('scroll', scrolled);
			removeEventListener('resize', resized);
			track.removeEventListener('focusin', focused);
			track.classList.remove('is-live');
			track.style.removeProperty('--len');
			for (const beat of beats) beat.classList.remove('on', 'near');
		}
	};
}

/** Starts the landing: the held stage where motion is welcome, and the page's ground colour everywhere. */
export function run(root: HTMLElement): () => void {
	const track = root.querySelector<HTMLElement>('.mw-track')!;
	const motion = matchMedia('(prefers-reduced-motion: no-preference)');
	// set on these two alone: a variable on <html> makes the browser restyle every element of the page
	const header = document.querySelector<HTMLElement>('.site-header')!;
	const stage = root.querySelector<HTMLElement>('.mw-stage')!;
	const sections = Array.from(root.querySelectorAll<HTMLElement>('[data-ground]'));
	let held: ReturnType<typeof hold> | null = null;
	let ground: HTMLElement | null = null;

	// the header and its button follow the section on screen; the buttons inside a section take its own colours
	const paint = () => {
		let next: HTMLElement;
		if (held && track.getBoundingClientRect().bottom > innerHeight * 0.5) next = held.ground();
		else {
			const under = sections.filter((section) => (!held || !track.contains(section)) && section.getBoundingClientRect().top <= (held ? innerHeight * 0.5 : 80));
			next = under.pop() ?? sections[0];
		}
		if (next === ground) return;
		ground = next;
		stage.style.backgroundColor = next.dataset.ground!;
		header.style.setProperty('--ground', next.dataset.ground!);
		if (next.dataset.song) header.style.setProperty('--song', next.dataset.song);
		else header.style.removeProperty('--song');
	};
	const start = () => {
		held?.stop();
		held = null;
		if (motion.matches) held = hold(track, () => held && paint());
		paint();
	};

	start();
	motion.addEventListener('change', start);
	addEventListener('scroll', paint, { passive: true });

	return () => {
		motion.removeEventListener('change', start);
		removeEventListener('scroll', paint);
		held?.stop();
		stage.style.backgroundColor = '';
		header.style.removeProperty('--ground');
		header.style.removeProperty('--song');
	};
}
