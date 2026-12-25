# TFAR Voice

Voice for [Task Force Arrowhead Radio](https://github.com/michail-nikolaev/task-force-arma-3-radio) (TFAR 1.0) without TeamSpeak. The Arma server hosts the voice server, so players don't need TeamSpeak, a plugin or any other voice program: they load the mod and join.

**[Steam Workshop](https://steamcommunity.com/sharedfiles/filedetails/?id=3854912496)**

Made for the **VTG** community and its modpack (VTG Core ships CBA and TFAR 1.0), but it works with any TFAR 1.0 setup.

TFAR Voice is built on [YARD](https://github.com/BrettMayson/yard) by BrettMayson. YARD did this for ACRE2, and TFAR Voice does the same for TFAR. The voice stack (transport, codec, audio, voice server and authority) comes from YARD. TFAR Voice is not affiliated with or endorsed by the YARD or TFAR teams.

## How it works

TFAR's scripts normally talk to TeamSpeak through the `task_force_radio_pipe` extension, and TFAR's TeamSpeak plugin decides who hears whom and applies the radio effects. TFAR Voice replaces both ends:

- **`tfar_voice_x64.dll`** answers the same protocol `task_force_radio_pipe` speaks. It contains a port of TFAR's TeamSpeak plugin logic to Rust: direct speech, SW/LR/airborne/underwater radios, speakers, intercom, antennas, spectators and dead players, the radio filters and effects, and the tangent sounds with their release delay.
- **The addon** leaves TFAR's own files untouched. At startup it compiles TFAR's plugin-facing functions with `task_force_radio_pipe` replaced by `tfar_voice` and puts them in the CBA function cache, so TFAR runs unchanged against the new extension.
- **The voice server** runs inside the Arma server process, as in YARD. Clients get a one-time token from the server over CBA events and connect to it over QUIC with Opus voice.

## Requirements

- [CBA A3](https://github.com/CBATeam/CBA_A3)
- TFAR 1.0 (tested with 1.0 build `41e4192`)
- Windows, for both clients and the server. Linux servers aren't supported yet.

The mod is whitelisted by BattlEye, so it works with BattlEye on (see [BattlEye](#battleye)).

TeamSpeak is not needed. If TeamSpeak with the TFAR plugin is running, close it.

## Players

1. Load `@tfar_voice` together with CBA and TFAR (for VTG: together with VTG Core).
2. **Options → Addon Options → TFAR Voice**: microphone mode (voice activation or push-to-talk), activation threshold, noise suppression, speech detection, automatic gain, microphone and output device.
3. **Options → Controls → Configure Addons → TFAR Voice**: push-to-talk for direct speech, microphone mute, and a connection status panel (ping, packet loss, microphone level).

TFAR's radio keys work as before. While a tangent is held, the microphone stays open. In the lobby and briefing everyone hears everyone without effects, like a TeamSpeak channel. TFAR's logic takes over when the mission starts.

The in-game settings and messages are in Ukrainian.

## Server administrators

1. Load `@tfar_voice` with `-mod=` (not `-serverMod`, clients need it too) and copy `keys/tfar_voice_*.bikey` to the server's `keys` folder.
2. In **Addon Options → TFAR Voice** (server settings), set the **public server address**: the IP or host name players use to reach the server. The environment variables `TFAR_VOICE_ADDRESS` and `TFAR_VOICE_PORT` override the settings.
3. Open **UDP port 9987** (or the port you set) in the firewall and on the router.
4. Voice quality (Opus bitrate) is a server setting.

### BattlEye

`tfar_voice_x64.dll` from the 1.0.0 release is whitelisted by BattlEye, so the mod works on servers with BattlEye on.

A whitelist entry covers one exact file. If you build the dll yourself, BattlEye blocks it on clients until that build is whitelisted too, so the server has to run with `BattlEye = 0`. When the extension doesn't load, the mod says so in chat. The server side is not affected: BattlEye doesn't block extensions on the dedicated server.

## Logs

- Client: `%LOCALAPPDATA%\Arma 3\tfar_voice.log`
- Server: `tfar_voice_server.log` in the same folder, or in the working directory
- RPT: lines starting with `[TFAR Voice]`. `TFAR functions patched: [true,true,true]` means the TFAR functions were redirected.
- `TFAR_VOICE_LOG` sets the log filter, for example `TFAR_VOICE_LOG=debug`.

## Building

You need Rust, CMake and a C compiler for the bundled Opus build, and [HEMTT](https://github.com/BrettMayson/HEMTT).

```sh
cd rust
cargo build --release -p tfar_voice_ext --features bundled-opus
cp target/release/tfar_voice.dll ../tfar_voice_x64.dll
cd ..
hemtt release
```

The mod is written to `.hemttout/release`. On Windows without MSVC, the `stable-x86_64-pc-windows-gnu` toolchain with a MinGW GCC works.

Tests: `cargo test -p tfar_voice_ext --features bundled-opus`. They cover the DSP, the plugin protocol, and an end-to-end voice server with two clients.

### Layout

- `addons/main`: the CBA addon (function patching, settings, keybinds, token exchange, server start)
- `rust/voice`: the voice stack from YARD (`proto`, `net`, `codec`, `server`, `client`). TFAR Voice adds a broadcast message for plugin commands such as tangent presses.
- `rust/tfar/ext`: the extension
  - `plugin`: the port of TFAR's TeamSpeak plugin (protocol, state, who hears whom, rendering)
  - `dsp`: filters, compressor, radio effects and spatialisation, ported from the plugin
  - `host.rs`: the hosted voice server
  - `voice.rs`: the client connection
  - `sounds`: TFAR's radio sounds

## Credits and license

- [YARD](https://github.com/BrettMayson/yard) by BrettMayson: the voice stack and the hosted voice server design. GNU GPL v3.
- [TFAR](https://github.com/michail-nikolaev/task-force-arma-3-radio) by Michail Nikolaev and the TFAR team: the plugin logic ported in `rust/tfar/ext` and the radio sounds. Arma Public License Share Alike (APL-SA).
- [CBA A3](https://github.com/CBATeam/CBA_A3).

The code is released under the GNU GPL v3 (see `LICENSE`). The parts adapted from TFAR (`rust/tfar/ext/src/plugin`, `rust/tfar/ext/src/dsp`, `rust/tfar/ext/sounds`) also remain under TFAR's APL-SA terms.
