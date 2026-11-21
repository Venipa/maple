<script lang="ts">
	import MenuPath from '$lib/components/docs/MenuPath.svelte';
	import Code from '$lib/components/docs/Code.svelte';
</script>

<svelte:head>
	<title>Logs · Maple docs</title>
</svelte:head>

<h1>Logs</h1>
<p class="summary">
	Maple keeps a log file on every platform. It never leaves your machine unless you send it to
	someone, and if you're filing a bug, please do.
</p>

<h2 id="location">Location</h2>
<p>
	<MenuPath steps={['Settings', 'General', 'Log file', 'Open log']} /> opens it in your default text editor.
	On Windows it opens in Notepad. Or find it yourself:
</p>
<table>
	<tbody>
		<tr><td>Linux</td><td><code>~/.local/state/maple/maple.log</code></td></tr>
		<tr><td>macOS</td><td><code>~/Library/Caches/maple/maple.log</code></td></tr>
		<tr><td>Windows</td><td><code>%LOCALAPPDATA%\maple\maple.log</code></td></tr>
	</tbody>
</table>
<p>
	The log is capped at 16 MB. When it fills up it becomes <code>maple.log.1</code> and a fresh file starts,
	so you never have more than 32 MB of logs. Maple also keeps only the last five runs, the current one
	included, so grab the log soon after something goes wrong. Every run begins with a line naming the version
	that wrote it.
</p>

<h2 id="verbose">More detail</h2>
<p>
	By default you get warnings and selected debug output. If a bug is hard to pin down, start Maple
	with <code>MAPLE_LOG=debug</code> and it logs everything.
</p>
<Code label="Linux" text="MAPLE_LOG=debug maple" />
<Code label="macOS, then start Maple" text="launchctl setenv MAPLE_LOG debug" />
<Code label="Windows, then start Maple" text="setx MAPLE_LOG debug" />
<p>
	On macOS and Windows the variable sticks around, and debug logs grow fast. Clear it when you're
	done with <code>launchctl unsetenv MAPLE_LOG</code> on macOS or
	<code>reg delete HKCU\Environment /v MAPLE_LOG /f</code> on Windows.
</p>

<h2 id="terminal">Terminal output</h2>
<p>
	Start Maple from a terminal and it also prints warnings to stderr. <code>RUST_LOG</code> controls that
	output and leaves the file alone. Windows builds don't open a console.
</p>
