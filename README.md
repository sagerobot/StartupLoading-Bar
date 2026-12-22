# Startup Loading Bar

A small Windows app that shows a real loading bar while your startup apps launch, and tells you when your PC is actually ready to use.

![The loading bar in the Synthwave theme, two of five apps loaded](docs/images/bar.webp)

Windows shows you the desktop long before it has finished starting. Discord, Steam, OneDrive and the rest keep loading for another minute or two, and you get no hint of when it ends. I wanted to see it, so I made a bar for it.

## Who it is for

- You have a pile of apps that start with Windows and you want to know when they are done.
- You want to see which of those apps are slow or heavy, and switch some off.
- You like your desktop to look a bit nicer than it has to.

## What it does

**The bar.** At sign-in, a bar appears with one segment per startup app. Each segment fills in when that app's process shows up. When everything is up you get a short "Ready" message, then the bar goes away and the app sits in the tray. The bar is click-through, so it never gets in the way of your mouse.

It learns as it goes. After a startup or two it knows which apps really launch and in what order, so it stops waiting for ones that don't. After three startups the message also shows your usual time, like "Ready (took 42s, usually 48s)".

**The Startup Manager.** Everything that starts with Windows in one list, from the registry, the Startup folders and Task Scheduler. For each app you can:

- see how long after sign-in it appears, and roughly how heavy it is compared with your other startup apps
- switch it off or back on
- open the folder it runs from, handy when you don't recognise the name
- rename it or hide it on the bar

![The Startup Manager, sorted by impact](docs/images/startup-manager.webp)

Switching an app off uses the same setting as Task Manager's Startup tab. Nothing is deleted, and you can turn it back on here or in Task Manager.

**Themes.** Glass, Minimal and Synthwave, each with adjustable colors, corners, blur and glow, plus a live preview.

![The Appearance page with the Synthwave theme open for customizing](docs/images/appearance.webp)

## Getting it running

Download the installer from the **[latest release](https://github.com/sagerobot/StartupLoading-Bar/releases/latest)** and run it. You need Windows 10 or 11. The installer isn't signed, so Windows may show a warning: choose **More info**, then **Run anyway**.

### Building it yourself

You need:

- [Node.js](https://nodejs.org/) (a current LTS version)
- [Rust](https://www.rust-lang.org/tools/install)
- the Microsoft C++ Build Tools and WebView2, as described in the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) (Windows 11 already has WebView2)

Then, in this folder:

```
npm install
npm run tauri build
```

The installers end up in `src-tauri/target/release/bundle/`, one in `nsis` (`.exe`) and one in `msi`. Run either one.

### First run

1. Start `startup-loading-bar` from the Start menu. The bar plays once with the apps you already have running, which usually takes about half a minute.
2. The Control Center opens. Pick a theme and look through the Startup Manager.
3. Go to **Behavior** and click **Enable early launch**. Windows asks for permission once.

Step 3 matters. **The app adds itself to startup the first time it runs**, but Windows starts ordinary startup apps late, so the bar would miss most of the show. Early launch uses a scheduled task instead, so the bar comes up first. The app itself does not run as administrator.

You can turn all of this off with **Behavior > Start with Windows**.

## Using it

Click the tray icon and choose **Open Control Center**, or start the app again from the Start menu.

| Page | What is there |
| --- | --- |
| Appearance | Theme, colors, fill speed, preview |
| Startup | Shortcuts to the Windows startup and power settings |
| Startup Manager | The list described above |
| Behavior | Start with Windows, bar position, how long "Ready" stays, tray and close behavior |

Settings and startup history are two small files in `%APPDATA%\StartupLoadingBar`. The app makes no network requests of its own.

## Good to know

- An app counts as loaded when its process appears, not when its window has finished drawing.
- Impact is an estimate from CPU and disk use, only meaningful compared with your other apps.
- Entries for all users and scheduled tasks need administrator rights to change, so they are shown but locked here.
- Anti-cheat entries such as Riot Vanguard are locked too, unless you unlock them under **Advanced**.
- Programs started through scripts, Microsoft Store apps and Windows' own components do not get a segment.
- If an app never starts, the bar gives up on it. The longest it will stay is about two and a half minutes.
- The bar only shows on your main monitor.
- **Before uninstalling**, turn off **Start with Windows**. The uninstaller does not remove the startup entry.

## Working on it

```
npm run tauri dev                  # run from source; does not add itself to startup
npm test                           # frontend tests
npx tsc --noEmit                   # type check
cd src-tauri && cargo test         # Rust tests
cd src-tauri && cargo run --example list_startup   # print what it detects
```

Only one copy runs at a time, so quit the installed one from the tray before using `tauri dev`.

It is built with Tauri 2: Rust in `src-tauri/src` (`detector` finds startup apps, `monitor` watches them launch), plain TypeScript in `src`. Themes are small files in `src/themes`. The design notes I worked from are in `docs/superpowers`; some of them are older than the code.

## License

MIT. See [LICENSE](LICENSE).
