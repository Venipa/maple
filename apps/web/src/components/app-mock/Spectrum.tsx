import { useEffect, useRef } from 'react';
import { usePlayer } from './player';

const BANDS = 32;
const RATE = 48000 / 2048; // frames per second of public/spectrum.bin
let recording: Promise<Uint8Array[]> | null = null;

/** public/spectrum.bin: gzip of byte deltas, 2 channels x 32 bands per frame. */
function load(): Promise<Uint8Array[]> {
	recording ??= fetch('/spectrum.bin')
		.then((response) => response.body!.pipeThrough(new DecompressionStream('gzip')))
		.then((stream) => new Response(stream).arrayBuffer())
		.then((buffer) => {
			const deltas = new Uint8Array(buffer);
			const width = BANDS * 2;
			const frames: Uint8Array[] = [];
			let previous = new Uint8Array(width);
			for (let at = 0; at + width <= deltas.length; at += width) {
				const frame = new Uint8Array(width);
				for (let band = 0; band < width; band += 1) frame[band] = (previous[band] + deltas[at + band]) & 255;
				frames.push(frame);
				previous = frame;
			}
			return frames;
		})
		.catch(() => []);
	return recording;
}

/** The app's now-playing visualizer, flat: bars and a wave line. It follows the sound while the
 *  track plays and the recorded spectrum otherwise. */
export function Spectrum({ className }: { className?: string }) {
	const canvas = useRef<HTMLCanvasElement>(null);
	const player = usePlayer();
	const listen = useRef(player.listen);
	listen.current = player.listen;

	useEffect(() => {
		const host = canvas.current;
		if (!host) return;
		const context = host.getContext('2d')!;
		const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
		const levels = new Array<number>(BANDS).fill(0);
		const heard = new Uint8Array(1024);
		let frames: Uint8Array[] = [];
		let visible = true;
		let clock = 0;
		let last = 0;
		let raf = 0;
		let accent = '#ff8a65';

		void load().then((loaded) => (frames = loaded));
		const size = () => {
			const ratio = window.devicePixelRatio || 1;
			const box = host.getBoundingClientRect();
			host.width = Math.max(1, Math.round(box.width * ratio));
			host.height = Math.max(1, Math.round(box.height * ratio));
			accent = getComputedStyle(host).color;
		};
		const watch = new ResizeObserver(size);
		watch.observe(host);
		const seen = new IntersectionObserver(([entry]) => (visible = entry.isIntersecting));
		seen.observe(host);
		size();

		const tick = (now: number) => {
			raf = requestAnimationFrame(tick);
			if (!visible) return;
			const step = last ? Math.min((now - last) / 1000, 0.25) : 0;
			last = now;
			let target: number[] = [];
			if (listen.current(heard)) {
				for (let band = 0; band < BANDS; band += 1) {
					const from = Math.floor(Math.pow(400, band / BANDS));
					const to = Math.max(from + 1, Math.floor(Math.pow(400, (band + 1) / BANDS)));
					let sum = 0;
					for (let bin = from; bin < to; bin += 1) sum += heard[bin];
					target.push(Math.min(Math.pow(sum / (to - from) / 255, 1.1) * 1.5, 1));
				}
			} else {
				clock += still ? 0 : step * 0.6;
				const frame = frames.length ? frames[Math.floor(clock * RATE) % frames.length] : null;
				target = Array.from({ length: BANDS }, (_, band) => (frame ? (frame[band] / 255) * 0.45 : 0.06));
			}
			const ease = 1 - Math.exp(-step / 0.05);
			for (let band = 0; band < BANDS; band += 1) levels[band] += (target[band] - levels[band]) * (step ? ease : 1);
			draw();
		};

		const draw = () => {
			const ratio = window.devicePixelRatio || 1;
			const wide = host.width / ratio;
			const high = host.height / ratio;
			context.setTransform(ratio, 0, 0, ratio, 0, 0);
			context.clearRect(0, 0, wide, high);
			const gap = 3;
			const column = (wide - gap * (BANDS - 1)) / BANDS;
			context.globalAlpha = 0.28;
			context.fillStyle = accent;
			levels.forEach((level, band) => {
				const tall = Math.max(high * Math.min(level, 1) * 0.8, 3);
				context.fillRect(band * (column + gap), high - tall, column, tall);
			});
			context.globalAlpha = 0.9;
			context.strokeStyle = accent;
			context.lineWidth = 2;
			context.beginPath();
			levels.forEach((level, band) => {
				const x = (band + 0.5) * (column + gap);
				const y = high - 2 - (high - 4) * Math.min(Math.max(level, 0.03), 1) * 0.8;
				if (band === 0) context.moveTo(0, y);
				context.lineTo(x, y);
			});
			context.stroke();
			context.globalAlpha = 1;
		};

		raf = requestAnimationFrame(tick);
		return () => {
			cancelAnimationFrame(raf);
			watch.disconnect();
			seen.disconnect();
		};
	}, []);

	return <canvas ref={canvas} className={className} aria-hidden="true" />;
}
