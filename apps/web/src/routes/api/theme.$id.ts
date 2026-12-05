import { themeFile } from '@/lib/data/themes';
import { createFileRoute } from '@tanstack/react-router';

/** The community theme Maple fetches for a `maple://download/theme?url=<id>` link. */
export const Route = createFileRoute('/api/theme/$id')({
	server: {
		handlers: {
			GET: ({ params }) => {
				const file = themeFile(params.id);
				if (file === undefined) return Response.json({ error: 'unknown theme' }, { status: 404 });
				return new Response(file, {
					headers: { 'content-type': 'application/json', 'cache-control': 'public, max-age=3600' }
				});
			}
		}
	}
});
