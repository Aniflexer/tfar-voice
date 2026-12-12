# TFAR Voice

Voice for Task Force Arrowhead Radio without TeamSpeak. The Arma server hosts the voice server, so players don't need TeamSpeak, a plugin or any other voice program: load the mod and join.

TFAR Voice is built on **YARD** by BrettMayson, which does the same for ACRE2. The voice stack comes from YARD, and TFAR's TeamSpeak plugin logic is ported into the mod's extension. TFAR itself stays unchanged.

Made for the **VTG** community: load it together with **VTG Core**, which already includes CBA A3 and TFAR 1.0. Outside VTG it works with any CBA A3 + TFAR 1.0 setup. Close TeamSpeak's TFAR plugin while playing.

## Features

- Direct speech and all TFAR radios: SW, LR, airborne, underwater, speakers, intercom, antennas
- TFAR's radio filters, effects and tangent sounds, ported from its plugin
- Spectators and dead players handled like in TFAR
- Voice activation with noise suppression and speech detection, or push-to-talk
- Automatic gain control
- Microphone and output device selection in the addon options
- Push-to-talk, mute and connection status keys
- In the lobby and briefing everyone hears everyone, like a TeamSpeak channel

## For server administrators

- Load the mod on the server with -mod (clients need it too) and copy the bikey
- Set the public server address in Addon Options, TFAR Voice (server settings)
- Open UDP port 9987
- **BattlEye must be disabled**: the extension isn't whitelisted by BattlEye, so it can't load on clients with BattlEye on

The in-game settings and messages are in Ukrainian.

## Links

- Source, documentation and issues: [github.com/Aniflexer/tfar-voice](https://github.com/Aniflexer/tfar-voice)
- YARD: [github.com/BrettMayson/yard](https://github.com/BrettMayson/yard)
- TFAR: [github.com/michail-nikolaev/task-force-arma-3-radio](https://github.com/michail-nikolaev/task-force-arma-3-radio)

Based on YARD (GNU GPL v3) and TFAR (APL-SA). Not affiliated with or endorsed by the YARD or TFAR teams.
