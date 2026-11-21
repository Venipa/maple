<svelte:head>
	<title>Vision · Maple docs</title>
</svelte:head>

<h1>Vision</h1>
<p class="summary">Who Maple is for, and what it will never be.</p>

<h2>TL;DR</h2>
<p>
	If you're just here to figure out if your feature request will be implemented, here's a quick
	guide:
</p>
<ul>
	<li>
		<b>No piracy.</b> Maple is a music player, not a music downloader or ripping tool. Exporting
		audio from YouTube Music, circumventing subscription requirements, and similar functionality
		will
		<u>never</u> be supported.
	</li>
	<li>
		<b>Maple is not VLC.</b> It will not reconstruct a broken file into something audible. If a file is
		broken, it is broken.
	</li>
	<li>
		<b>Two sources, no more.</b> Maple plays YouTube Music and the files on your computer. Other streaming
		services are out of scope.
	</li>
</ul>

<h2 id="what-it-is">What is Maple?</h2>
<p>
	Maple is a standalone desktop client for YouTube Music and your local music files. It is a native
	app written in Rust, with no Chromium or web view behind it, and it aims to look and feel like a
	first-party client.
</p>
<p>
	It is a fork of <a href="https://github.com/sonorahq/sonora">Sonora</a>, a multi-service player,
	reduced to the one service and the local library it was built around. The interface, the themes
	and the playback engine come from that work, and everything that only served other streaming
	services has been removed.
</p>

<h3>Local music</h3>
<p>
	Local files are a first-class source, with lyrics, tags and playlists. We decided to
	<b>stop trying to fix broken files</b>. If a file doesn't follow a standard, it will fail to play.
	There are many tools to repair those, and Maple was never meant to be one of them.
</p>

<h2 id="direction">Where is it heading?</h2>
<p>
	There are features on the <a href="/docs/roadmap">roadmap</a>. Even when there are none left,
	there will always be things to improve.
</p>
