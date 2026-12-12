private _plugin = "\z\tfar\addons\core\functions\plugin\fnc_%1.sqf";
private _list = [
    ["TFAR_fnc_onMissionEnd", "\z\tfar\addons\core\functions\events\fnc_onMissionEnd.sqf"],
    ["TFAR_fnc_processPlayerPositions", "\z\tfar\addons\core\functions\fnc_processPlayerPositions.sqf"]
];
{
    _list pushBack [format ["TFAR_fnc_%1", _x], format [_plugin, _x]];
} forEach [
    "getTeamSpeakChannelID", "getTeamSpeakChannelName", "getTeamspeakPluginVersion",
    "getTeamSpeakServerName", "getTeamSpeakServerUID", "isSpeaking", "isTeamSpeakPluginEnabled",
    "pluginNextDataFrame", "processTangent", "releaseAllTangents", "sendFrequencyInfo",
    "sendPlayerInfo", "sendPlayerKilled", "sendSpeakerRadios", "setPluginSetting"
];
[_list] call compileScript ["\z\tfar_voice\addons\main\fnc_patch.sqf"];
