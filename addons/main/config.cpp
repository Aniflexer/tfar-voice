#include "script_version.hpp"

class CfgPatches {
    class tfar_voice_main {
        name = "TFAR Voice";
        units[] = {};
        weapons[] = {};
        requiredVersion = 2.18;
        requiredAddons[] = {"cba_main", "cba_xeh", "cba_settings", "cba_keybinding", "tfar_core", "tfar_antennas"};
        author = "TFAR Voice";
        version = "1.0.0";
        versionStr = "1.0.0";
        versionAr[] = {MAJOR, MINOR, PATCH};
    };
};

class CfgMods {
    class tfar_voice {
        dir = "@tfar_voice";
        name = "TFAR Voice";
        picture = "";
        hideName = 0;
        hidePicture = 1;
        actionName = "";
        action = "";
        description = "Голос для TFAR без TeamSpeak: голосовий сервер працює всередині сервера Arma.";
    };
};

// TFAR compiles its functions through CBA's cache in uiNamespace. These replace TFAR's own
// preStart/preInit entries: they first cache the functions that talk to "task_force_radio_pipe",
// rewritten to talk to "tfar_voice", then run TFAR's original scripts unchanged.
class Extended_PreStart_EventHandlers {
    class tfar_core {
        init = "call compileScript ['\z\tfar_voice\addons\main\XEH_preStart_tfar.sqf']";
    };
};

class Extended_PreInit_EventHandlers {
    class tfar_core {
        init = "call compileScript ['\z\tfar_voice\addons\main\XEH_preInit_tfar.sqf']";
        disableModuload = 1;
    };
    class tfar_antennas {
        init = "call compileScript ['\z\tfar_voice\addons\main\XEH_preInit_antennas.sqf']";
    };
    class tfar_voice_main {
        init = "call compileScript ['\z\tfar_voice\addons\main\XEH_preInit.sqf']";
        disableModuload = 1;
    };
};

class Extended_PostInit_EventHandlers {
    class tfar_voice_main {
        init = "call compileScript ['\z\tfar_voice\addons\main\XEH_postInit.sqf']";
        disableModuload = 1;
    };
};
