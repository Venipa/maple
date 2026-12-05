import { ScrollArea } from '@/components/ui/scroll-area';
import { CodeBlock, Pre } from 'fumadocs-ui/components/codeblock';
import { useRef, type ComponentProps, type KeyboardEvent } from 'react';

const STEP = 40;

/**
 * The docs code block: Fumadocs' frame (title, copy button) around a ScrollArea instead of its native
 * overflow. Fumadocs keeps its own frame focusable and that can't be turned off, so it stays the one tab
 * stop and passes the scroll keys on to the area inside.
 */
export function DocsCodeBlock({ children, ...props }: ComponentProps<'pre'>) {
	const area = useRef<HTMLDivElement>(null);
	const keys = (event: KeyboardEvent<HTMLDivElement>) => {
		const box = area.current;
		if (!box || event.target !== event.currentTarget) return;
		const page = box.clientHeight * 0.9;
		const moves: Record<string, [number, number]> = {
			ArrowDown: [0, STEP],
			ArrowUp: [0, -STEP],
			ArrowRight: [STEP, 0],
			ArrowLeft: [-STEP, 0],
			PageDown: [0, page],
			PageUp: [0, -page],
			Home: [0, -box.scrollHeight],
			End: [0, box.scrollHeight]
		};
		const move = moves[event.key];
		if (!move) return;
		event.preventDefault();
		box.scrollBy({ left: move[0], top: move[1] });
	};
	return (
		<CodeBlock {...(props as ComponentProps<typeof CodeBlock>)} viewportProps={{ className: 'overflow-hidden! py-0! max-h-none!', onKeyDown: keys }}>
			<ScrollArea axis="both" viewportRef={area} viewportClassName="max-h-[600px] py-3.5">
				<Pre>{children}</Pre>
			</ScrollArea>
		</CodeBlock>
	);
}

/** Docs tables scroll sideways on narrow screens through the same area. */
export function DocsTable(props: ComponentProps<'table'>) {
	return (
		<ScrollArea axis="horizontal" className="prose-no-margin my-6">
			<table {...props} />
		</ScrollArea>
	);
}
