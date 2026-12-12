[[
    ["tfar_antennas_fnc_pluginAddRadioTower", "\z\tfar\addons\antennas\functions\fnc_pluginAddRadioTower.sqf"],
    ["tfar_antennas_fnc_pluginRemoveRadioTower", "\z\tfar\addons\antennas\functions\fnc_pluginRemoveRadioTower.sqf"]
]] call compileScript ["\z\tfar_voice\addons\main\fnc_patch.sqf"];
call compileScript ["\z\tfar\addons\antennas\XEH_preInit.sqf"];
