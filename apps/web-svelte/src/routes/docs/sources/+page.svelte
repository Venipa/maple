<script lang="ts">
	import AppButton from '$lib/components/docs/AppButton.svelte';
	import MenuPath from '$lib/components/docs/MenuPath.svelte';
</script>

<svelte:head>
	<title>Sources · Maple docs</title>
</svelte:head>

<h1>Sources</h1>
<p class="summary">
	Maple plays from two places: your YouTube Music account and the music files on your computer. Both
	sit side by side in the library, and you don't have to use either.
</p>

<h2 id="youtube">YouTube Music</h2>
<p>
	The first launch walks you through signing in. There are three ways to log in: a Google login
	window, pasting your cookies manually, or guest mode. None of them needs Premium, though Premium
	gives you the higher audio quality. You can add more than one account and switch between them
	under <MenuPath steps={['Settings', 'Account']} />.
</p>

<h2 id="local-files">Local files</h2>
<p>
	Add folders under <MenuPath steps={['Settings', 'Account', 'Music folders']} />. Maple scans them,
	subfolders and symlinks included. After the first read it only checks files whose size or date
	changed, so later scans are quick. It doesn't watch the folders while it runs, though. Hit <AppButton>
		Rescan
	</AppButton> after you add music.
</p>
<ul>
	<li>MP3, FLAC, M4A, MP4, AAC, OGG, Opus, WAV, AIFF, WavPack, APE, WebM and MKA are supported.</li>
	<li>
		A track with several artist tags shows each artist separately. Maple never splits a single tag
		on commas, ampersands or "feat.", and artist names that differ only in capitalization count as
		one artist.
	</li>
	<li>
		Covers are loaded from the embedded art, or from <code>cover.*</code> or <code>folder.*</code>
		in the same folder. Use JPG, JPEG, PNG or WebP. Artist pictures come from a scanned folder whose name
		matches the artist, using <code>artist.*</code>, <code>folder.*</code> or
		<code>cover.*</code> in those formats.
	</li>
	<li>
		Lyrics come from a <code>.ttml</code> or <code>.lrc</code> file next to the track, or from the tags.
	</li>
</ul>

<h3 id="local-playlists">Importing and exporting playlists</h3>
<p>
	Import an M3U or M3U8 file with <strong>Import playlist…</strong> on your local Playlists page,
	from its button or right-click menu. Songs that aren't in your library are left out. To export a
	local playlist, right-click it and choose <strong>Export playlist…</strong>. An export saved next
	to your music lists songs by relative path.
</p>

<h3 id="local-tags">Editing tags</h3>
<p>
	Right-click one local track and choose <strong>Edit tags</strong>. Saving writes the changes to
	the audio file and updates the library. The album artist tag controls album grouping. If it is
	missing, tracks with the same album name in the same folder stay together even when their track
	artists differ.
</p>

<h3 id="local-lyrics">Local lyrics</h3>
<p>
	Enable <strong>Local</strong> under <MenuPath steps={['Settings', 'Lyrics', 'Lyrics sources']} /> to
	use lyrics from a track's tags or a matching <code>.ttml</code> or <code>.lrc</code> file. TTML files
	and TTML in the lyrics tag can be timed word by word. Drag the sources to rank them. Synced lyrics beat
	plain text, and among synced lyrics the higher source wins, even when a lower one has them word by word.
</p>
<p>
	To keep your local track metadata off online lyrics services, turn off
	<MenuPath steps={['Settings', 'Lyrics', 'Look up lyrics for local files']} />. Lyrics from your
	files still work.
</p>

<h2 id="quality">Audio quality</h2>
<p>
	Pick a level in <MenuPath steps={['Settings', 'Playback', 'Streaming quality']} />. If your plan
	or the track doesn't have it, the next level down plays.
</p>
<table>
	<thead>
		<tr><th>Source</th><th>Levels</th></tr>
	</thead>
	<tbody>
		<tr>
			<td>YouTube Music</td>
			<td>High: AAC up to 256 kbps with Premium. Normal: 128 kbps. Low: 48 kbps.</td>
		</tr>
		<tr><td>Local files</td><td>The file as it is</td></tr>
	</tbody>
</table>
<p>
	To keep music for offline use, see <a href="/docs/downloads">Downloads and offline</a>.
</p>
