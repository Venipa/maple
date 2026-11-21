<script lang="ts">
	import Code from '$lib/components/docs/Code.svelte';
	import MenuPath from '$lib/components/docs/MenuPath.svelte';

	const cli = `maple session start
maple session join 123456
maple session leave`;
</script>

<svelte:head>
	<title>Sessions · Maple docs</title>
</svelte:head>

<h1>Sessions</h1>
<p class="summary">
	Listen to the same music with friends, in step. Sessions work with YouTube Music.
</p>

<h2 id="maple-session">Maple Session</h2>
<p>
	Press the Sessions button in the player bar and choose <strong>Start a Session</strong>. Share the
	six-digit code. Friends join with <strong>Join a Session…</strong> and type it in.
</p>
<p>
	When anyone in the Session plays a song, pauses or seeks, it happens for everyone. Everyone has to
	be signed in to YouTube Music. Local files are never shared.
</p>
<p>
	<strong>Leave Session</strong> takes you out. When the host leaves, the Session ends for everyone. An
	accent dot on the Sessions button means you're in one.
</p>

<h2 id="members">Members</h2>
<p>
	Open <strong>Members</strong> from the Sessions button to see who is listening with you. The host can
	remove people from there.
</p>

<h2 id="settings">Settings</h2>
<p>
	Turn off <MenuPath steps={['Settings', 'Playback', 'Sessions', 'Show the Sessions button']} /> to hide
	the button.
</p>
<p>
	To run Sessions through your own server, turn off <strong>
		Use the official Maple Sessions server
	</strong>, type the address and press <strong>Save</strong>. The address is saved only once the
	server answers. A bare host name means <code>wss://</code> and the <code>/ws</code> path.
</p>

<h2 id="command-line">From the command line</h2>
<p>
	<code>maple session</code> prints the Session you're in. <code>join</code> without a code opens
	the dialog to type one. See <a href="/docs/command-line">Command line</a>.
</p>
<Code text={cli} />
