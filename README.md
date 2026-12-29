<div align="center">

<img src=".github/assets/banner.png" alt="Glasswing Client" width="760">

**A fast, clean Minecraft 1.8.9 client, written in Rust.**

</div>

Glasswing is not Minecraft with mods added on top. It is a separate game client
that joins 1.8.8 and 1.8.9 servers, without Java.

> [!WARNING]
> Glasswing is in early development and has no downloads yet. Expect bugs.

| Start menu | Right Shift menu |
| --- | --- |
| <img src=".github/assets/start-menu.png" alt="The Glasswing start menu"> | <img src=".github/assets/glass-menu.png" alt="The glass menu with the mods as cards"> |

## What it has

- **A glass menu.** Press **Right Shift** in game: the panel frosts and bends the
  world behind it, and everything around it stays sharp.
- **40 built-in mods**: armor status, keystrokes, CPS, FPS, ping, potion effects,
  toggle sprint, zoom, a HUD editor and more.
- **Modern Crouch**: the smooth, deeper crouch camera of 1.21.11. Only the
  picture changes; aim, reach and packets stay 1.8.
- **Privacy**: nothing is sent to cape services unless you turn the Capes mod on.

Nothing in it plays for you: no auto-clicking, aim help or reach.

## Good to know

- You need your own copy of Minecraft: Java Edition. No Minecraft files are in
  this repository; the client downloads them from Mojang the first time.
- Servers decide which clients they allow. Check the rules before you join.

## Build it

Install [Rust](https://rustup.rs), then:

```sh
git clone https://github.com/Ubuunntuu/glasswing-client.git
cd glasswing-client
cargo build --release
```

On Debian and Ubuntu, install `libasound2-dev` and `pkg-config` first. The game is
`target/release/cindral` (the program keeps its original file name for now).

## Credits

Glasswing is based on [Cindral](https://github.com/aeromv/cindral) by AeroMV and
its contributors, who wrote the engine. Thank you!

## License

MIT or Apache 2.0, your choice ([LICENSE-MIT](LICENSE-MIT),
[LICENSE-APACHE](LICENSE-APACHE)), like Cindral. The menu font is
[Inter](https://rsms.me/inter/) (SIL Open Font License 1.1).

Not an official Minecraft product. Not approved by or associated with Mojang or
Microsoft.
