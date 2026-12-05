import { env } from 'cloudflare:workers';
import handler, { createServerEntry } from '@tanstack/react-start/server-entry';
import { themesApi } from '../worker';

// The Durable Objects must be exports of the worker's main module.
export { Downloads } from '../worker';
export { Submissions } from '../worker/submit';

export default createServerEntry({
	fetch(request, opts) {
		if (new URL(request.url).pathname.startsWith('/api/themes/')) {
			return themesApi.fetch(request, env as never);
		}
		return handler.fetch(request, opts);
	}
});
