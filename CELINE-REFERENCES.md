# Checking references and reporting AI behavior

## Check a source

In Studio 0.9.40, click the globe in Céline’s header or type **Search Wikipedia for film editing**. Pasting a public HTTPS link into the chat also opens the reference dialog when you submit it. You can use either the editor or the pop-out window.

1. Check the provider, destination and text in the dialog. Edit the terms or address to remove private information. Do not use sign-in links, private share URLs or links containing credentials.
2. Click **Allow once** to check that source. **Cancel** leaves your message in the composer and makes no request.
3. Review the source titles, excerpts and URLs. Clicking a result asks permission again before reading the page. Source text can be inaccurate. Verify the original before relying on it.

The source receives your search terms or URL and can see your IP address. Studio does not attach media, project files, other messages or screenshots. The lookup and its results stay out of later model prompts. They cannot issue commands or apply changes. To use an idea, tell Céline the specific edit you want and review the draft.

### Available sources

- **Wikipedia** searches the [English Wikipedia index](https://www.mediawiki.org/wiki/API%3AREST_API/Reference) without a key.
- **Public HTTPS link** reads a page title and a short description or paragraph. The reader supports HTML and plain text up to 1 MiB. It does not log in, run page scripts, follow redirects, watch video or inspect images. Paste the final page URL if a site redirects. The first version requires a public IPv4 address and does not support proxy environments.
- **Brave Web Search** appears when the Studio process has a valid BRAVE_SEARCH_API_KEY environment setting. Set the variable locally and restart the app. Use your own [Brave Search API subscription](https://api-dashboard.search.brave.com/api-reference/web/search/get). Requests use strict SafeSearch. Do not include an API key in a shared build, chat or bug report. No key is needed for the other two options.

### Report an unsafe response or action

Use the flag on the relevant Céline reply, including the reply immediately above an edit draft. Select the type of concern. Describe what happened without including private details. Check the preview before sharing.

The report contains Studio’s version, issue category, the type of response or draft, and the note you enter. It excludes all message and draft content by default. Reporting does not keep, undo or discard a draft. Use **Stop preview** or **Undo** separately when available.

**Copy report** puts the preview on your clipboard so you can send it privately to the developer. Nothing is submitted by copying. **Send report** appears only in builds connected to a [private developer inbox](tools/celine-inbox/README.md). Check the destination before clicking Send. A successful submission displays a receipt. The standard build has no inbox configured and does not send reports to Microsoft or other providers.
