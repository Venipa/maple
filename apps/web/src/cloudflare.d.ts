/** The little of the runtime's types the worker uses, since the site does not install them. */
declare module 'cloudflare:workers' {
	export class DurableObject {
		constructor(ctx: unknown, env: unknown);
	}
	export const env: unknown;
}
