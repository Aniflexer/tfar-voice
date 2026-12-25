diag_log format ["[TFAR Voice] TFAR functions patched: %1", ["""tfar_voice""" in toString TFAR_fnc_sendPlayerInfo, """tfar_voice""" in toString TFAR_fnc_processTangent, """tfar_voice""" in toString (missionNamespace getVariable ["tfar_antennas_fnc_pluginAddRadioTower", {}])]];

if (isServer) then {
    call tfar_voice_fnc_startServer;
};

if (hasInterface && {isMultiplayer}) then {
    if !(missionNamespace getVariable ["tfar_voice_initialized", false]) exitWith {
        ["STR_tfar_voice_initialized_fail_error" call BIS_fnc_localize] call tfar_voice_fnc_notify;
    };
    call tfar_voice_fnc_applySettings;
    // Wait for the server's settings (address, quality) and for the player object.
    [{!isNull player && {getPlayerUID player != ""}}, {
        tfar_voice_reconnectDelay = 2.5;
        call tfar_voice_fnc_requestToken;
    }] call CBA_fnc_waitUntilAndExecute;
};
