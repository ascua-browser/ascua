# Ascua privacy policy

*[Leer en español](PRIVACY.es.md)*

This document describes Ascua 0.4.0, the Windows browser published at <https://github.com/ascua-browser/ascua>.

Ascua has **no telemetry, no analytics and no crash reporting of its own**, has no user accounts and does not sync your data anywhere. The project runs no servers. Like any browser it uses the network for the pages you visit, and it also makes a few connections on its own, listed below.

Ascua is built on Microsoft's WebView2 runtime, which has its own network behavior (see [Microsoft WebView2](#microsoft-webview2)).

## Connections Ascua makes on its own

### 1. Update check and download

| | |
|---|---|
| Destination | GitHub: `api.github.com` (release list of `ascua-browser/ascua`) and the release files hosted on GitHub |
| Purpose | Find out whether there is a newer version and download it |
| When | About 30 seconds after startup, then every 24 hours, when you turn the setting back on, and when you ask for a check in Settings. Only in copies installed or unpacked from a release, not in builds run from source |
| What is sent | An ordinary HTTPS request. Ascua adds no identifier. As with any connection, GitHub sees your IP address and the standard request headers |
| How to turn it off | Settings → turn off "Check for and install updates automatically", or set the environment variable `ASCUA_NO_UPDATE=1` |

With the setting off nothing is checked, and a version that had already been downloaded is not installed on its own at startup: only if you ask for it with "restart to update".

### 2. Ad and tracker blocking lists

| | |
|---|---|
| Destinations | `https://easylist.to/easylist/easylist.txt`<br>`https://easylist.to/easylist/easyprivacy.txt`<br>`https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters.txt`<br>`https://raw.githubusercontent.com/brave/adblock-resources/master/dist/resources.json` |
| Purpose | Keep the built-in blocker's rules and scripts up to date |
| When | At startup, if any of these files is missing or more than 7 days old; also right after you turn the setting back on |
| What is sent | An ordinary HTTPS download, through the Windows system proxy if one is configured. Ascua adds no identifier and nothing about your browsing. The server sees your IP address and the standard request headers |
| How to turn it off | Settings → Ad blocking → turn off "Update blocking lists", or set the environment variable `ASCUA_NO_FILTER_UPDATE=1`. Turning off blocking for a site does not stop the download |

With it off, no request is made and the lists already downloaded are still used, however old. If none has been downloaded, network requests are not filtered and the app says so.

### 3. Searches

Text typed in the address bar, the command palette or the new tab page that is not an address is sent to your search engine when you confirm it. The default is DuckDuckGo; you can choose Google, Bing, Brave, Startpage or your own URL in Settings. Address bar suggestions come from your local history: nothing is sent while you type. The search provider's privacy policy applies.

### Assistant

Ascua has no AI of its own and never sends the content of a page to anyone on its own. If you choose an assistant (ChatGPT, Claude or Grok), its website is opened only when you use the assistant button, the keyboard shortcut, a command or the new tab link, with your own session, like any other site. It shows in a side panel, or in a tab if the window is too narrow or you ask for one.

When you ask from the command palette, the question goes in the address that is loaded, and some of those sites send it as soon as they open:

| Command | What goes in the address |
|---|---|
| Ask the assistant what you typed | Your text, up to 2,000 characters |
| "Ask about this page" | The address of the page without its username or password, including its path, query and fragment. Never the page content. It is only offered on web pages (`http` or `https`) in tabs that are not private |

The assistant is never private: it uses the same cookies and cache as your normal tabs, also when you ask what you typed while a private tab is in front. What you see in the side panel is not added to Ascua's history or saved session. When the assistant opens in a tab it is a normal tab, so its address, which can include your question, is saved in history and in the session.

The assistant's privacy policy applies. With "None" in Settings there is no button, shortcut, command, panel or new tab link.

### Everything else

Other traffic comes from what you do: the pages you open (including their icons and other resources) and the files you download. The shortcuts on the new tab page (GitHub, YouTube, Reddit and the assistant you choose) connect only if you click them.

## Communication inside your computer

Only one Ascua runs for each data folder. If you start it again, for example by opening a link or a file with it, the new process hands over what you asked for to the one already running and closes. It uses a Windows named pipe that rejects remote connections: nothing goes to the network. The message only carries the web address or local file to open, or the request for a new tab, and it opens in a normal tab.

To avoid installing an update while another copy is running, Ascua also checks which programs are running on the computer. It does not store or send that list.

## Data stored on your computer

Everything is kept in `%APPDATA%\ascua` (or in the folder named by `ASCUA_DATA_DIR`, if you set it):

| Item | Contents |
|---|---|
| `ascua.db` | Open tabs and tab groups, history, bookmarks, settings, sites where you turned blocking off, and the download list |
| `webview2-data\` | The WebView2 profile: cookies, cache, site storage and the other data the runtime keeps |
| `filters\` | The downloaded blocking lists |
| `logs\` | Diagnostic logs. For normal tabs they record **at most the host name**, not full addresses, for example of blocked requests and of pages that open new windows. **Nothing from private tabs records an address, host or title.** Each file is limited to 1 MB; when it is full it becomes `<name>.1`, replacing the previous one. They are not sent anywhere. Logs left by earlier versions, which could contain full addresses, are emptied once when 0.1.3 first starts |

If you set the environment variable `ASCUA_DEBUG_LOG_URLS=1`, meant only for debugging, the logs record full addresses for normal tabs (never for private ones).

Outside that folder:

- Downloaded files go to your Downloads folder or the one you choose in Settings.
- The installed program, and the update packages it downloads, live in `%LocalAppData%\AscuaBrowser`.
- The installer and updater (Velopack) writes its log under `%LocalAppData%\velopack`.

**Private tabs** use WebView2's InPrivate mode: they are not added to history, the saved session or the download list, their cookies and cache are not kept, and the diagnostic logs do not record their addresses, hosts or titles. If you turn blocking off for a site from a private tab, the change lasts until you close Ascua and is not saved. Bookmarks you add and files you download from a private tab are kept. Private browsing does not hide you from your network, your internet provider or the sites you visit.

### Deleting your data

You can delete cookies for a single site from the site information panel, remove bookmarks and clear the download list from the app. Ascua does not yet have a button to clear history or logs: to remove everything, close Ascua and delete `%APPDATA%\ascua`. See also [how to uninstall](README.md#desinstalación).

## Microsoft WebView2

Pages are rendered by the WebView2 runtime, a Microsoft component installed on your system. It behaves on the network in its own ways, for example through Microsoft Defender SmartScreen, and Ascua does not control what it sends to Microsoft. Ascua starts WebView2 with options aimed only at memory use and does not turn SmartScreen or other Microsoft services off or on. See Microsoft's [Data and privacy in WebView2](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/data-privacy).

## Third parties

GitHub, EasyList, the search engine and the assistant you choose, the sites you visit and Microsoft handle the requests they receive under their own policies. GitHub's is the [GitHub General Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

## Changes and questions

Changes to this policy are recorded in the repository history. Questions can be raised as an [issue](https://github.com/ascua-browser/ascua/issues), which is public.
