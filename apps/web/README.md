# Maple website

The website for [Maple](https://github.com/Venipa/maple), a native desktop client for YouTube Music and local files, at <https://v2.youtube-music.app>. SvelteKit with `adapter-static`, plus a Cloudflare worker (`worker/`) for the theme gallery's download counts and theme submissions.

```sh
bun run web:dev      # from the repository root
bun run web:build
bun run --filter @ytm-maple/web check
```

Themes live in `src/lib/themes` and are served at `/themes`. Everything about deploying (`wrangler.toml`) is unset on purpose: the owner adds the Cloudflare account, route and secrets.

## Licence and credits

The code and text of this website are under the MIT License, see `LICENSE`. The licence does not cover the Maple name and logo, or the images in `static/`.

This website is based on the [Sonora website](https://github.com/sonorahq/website) (MIT, copyright Sonora contributors), copied at commit `6e6a84a` and rebranded for Maple.
