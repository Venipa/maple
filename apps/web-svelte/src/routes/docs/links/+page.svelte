<script lang="ts">
	import Code from '$lib/components/docs/Code.svelte';

	const bookmark =
		"javascript:void(location.href='maple://open?url='+encodeURIComponent(location.href))";
</script>

<svelte:head>
	<title>Opening links · Maple docs</title>
</svelte:head>

<h1>Opening links</h1>
<p class="summary">
	Open a song, album, artist or playlist from its YouTube Music link, or send the current browser
	page to Maple.
</p>
<p class="note">
	Search links, browser handoffs and YouTube handles are coming in the next release.
</p>

<h2 id="search">From search</h2>
<p>
	Paste a supported music link into Maple's search field. Choose <strong>Open link in Maple</strong>
	to open the linked page. If you aren't signed in, Maple asks you to sign in first.
</p>
<p>
	Suggestions show the linked item and matches for its title or artist name. Press <kbd>Enter</kbd>
	or click Search to see full results for that name. The <strong>Open link in Maple</strong> action remains
	available while metadata loads.
</p>
<p>
	YouTube Music links such as <code>https://music.youtube.com/channel/UC…</code> open an artist
	page. YouTube <code>/@handle</code> links also open artist pages after Maple looks up the channel. That
	lookup needs an internet connection.
</p>

<h2 id="browser">From your browser</h2>
<p>
	Create a bookmark named <strong>Open in Maple</strong> and paste the following into its URL field.
</p>
<Code text={bookmark} />
<p>
	Visit a supported music page and click the bookmark. Allow your browser to open Maple when
	prompted. Maple must be installed with its <code>maple:</code> URL handler registered.
</p>
<p>
	Keep the bookmark on your bookmarks bar for quick access. Regular music links still open in your
	browser. Click the bookmark when you want to send that page to Maple.
</p>

<h2 id="other-apps">From other apps</h2>
<p>
	Apps and websites can link to <code>maple://open?url=&lt;encoded-url&gt;</code>. Encode the entire
	music URL with <code>encodeURIComponent</code>, including its query parameters.
</p>
<p>
	You can also pass a music URL directly to the <a href="/docs/command-line">command line</a>. This
	starts Maple if needed or opens the link in the running app.
</p>
<Code text={'maple "https://music.youtube.com/channel/UCJls2FMEbRYxi28jcuKe2vA"'} />
