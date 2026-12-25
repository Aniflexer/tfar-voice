// TFAR Voice: settings, keybinds, extension callbacks.

tfar_voice_fnc_ext = {
    params ["_function", ["_args", []]];
    ("tfar_voice" callExtension [_function, _args]) params [["_result", ""], ["_code", -1]];
    if (_code != 0) then {
        diag_log format ["[TFAR Voice] %1 %2 failed: %3 (%4)", _function, _args, _result, _code];
    };
    _result
};

tfar_voice_fnc_notify = {
    params ["_text"];
    if (hasInterface) then {systemChat format ["TFAR Voice: %1", _text]};
    diag_log format ["[TFAR Voice] %1", _text];
};

tfar_voice_fnc_applySettings = {
    if (!hasInterface || {!(missionNamespace getVariable ["tfar_voice_initialized", false])}) exitWith {};
    private _open = missionNamespace getVariable ["tfar_voice_vadThreshold", -45];
    ["vox:settings", [missionNamespace getVariable ["tfar_voice_mode", "vad"], _open, _open - 5]] call tfar_voice_fnc_ext;
    ["vox:noise", [missionNamespace getVariable ["tfar_voice_noiseSuppression", true], missionNamespace getVariable ["tfar_voice_speechDetection", true]]] call tfar_voice_fnc_ext;
    ["vox:agc", [missionNamespace getVariable ["tfar_voice_agc", true], -20, 15]] call tfar_voice_fnc_ext;
    ["vox:quality", [missionNamespace getVariable ["tfar_voice_quality", 2]]] call tfar_voice_fnc_ext;
    ["audio:select", [missionNamespace getVariable ["tfar_voice_input", ""], missionNamespace getVariable ["tfar_voice_output", ""]]] call tfar_voice_fnc_ext;
};

tfar_voice_fnc_requestToken = {
    if (!hasInterface || {!isMultiplayer}) exitWith {};
    if !(missionNamespace getVariable ["tfar_voice_initialized", false]) exitWith {};
    if ((["voice:status"] call tfar_voice_fnc_ext) in ["connected", "connecting"]) exitWith {};
    ["tfar_voice_requestToken", [getPlayerUID player, clientOwner]] call CBA_fnc_serverEvent;
};

tfar_voice_fnc_scheduleReconnect = {
    if (missionNamespace getVariable ["tfar_voice_reconnectPending", false]) exitWith {};
    tfar_voice_reconnectPending = true;
    tfar_voice_reconnectDelay = ((missionNamespace getVariable ["tfar_voice_reconnectDelay", 2.5]) * 2) min 30;
    [{
        tfar_voice_reconnectPending = false;
        call tfar_voice_fnc_requestToken;
    }, [], tfar_voice_reconnectDelay] call CBA_fnc_waitAndExecute;
};

tfar_voice_fnc_status = {
    private _stats = parseSimpleArray (["voice:stats"] call tfar_voice_fnc_ext);
    _stats params [["_state", "?"], ["_address", ""], ["_rtt", 0], ["_lossOut", 0], ["_lossIn", 0], ["_kin", 0], ["_kout", 0], ["_playing", 0], ["_error", ""]];
    private _level = parseNumber (["audio:level"] call tfar_voice_fnc_ext);
    private _stateText = switch (_state) do {
        case "connected": {"<t color='#7fd67f'>"+ ("STR_tfar_voice_connected" call BIS_fnc_localize) +"</t>"};
        case "connecting": {"<t color='#e6c55a'>"+ ("STR_tfar_voice_connecting" call BIS_fnc_localize) +"</t>"};
        default {"<t color='#e06c6c'>"+ ("STR_tfar_voice_state_default" call BIS_fnc_localize) +"</t>"};
    };
    hintSilent parseText format [
        "<t size='1.2'>TFAR Voice</t><br/>Стан: %1<br/>Сервер: %2<br/>Пінг: %3 мс<br/>Втрати: вих %4%% / вх %5%%<br/>Трафік: %6 / %7 кбіт/с<br/>Говорять зараз: %8<br/>Мікрофон: %9 dB%10", // TODO: 
        _stateText, _address, round _rtt, _lossOut toFixed 1, _lossIn toFixed 1, round _kin, round _kout, _playing, round _level,
        ["", format ["<br/><t color='#e06c6c'>%1</t>", _error]] select (_error != "")
    ];
};

addMissionEventHandler ["ExtensionCallback", {
    params ["_name", "_function", "_data"];
    if (_name != "tfar_voice") exitWith {};
    private _args = parseSimpleArray _data;
    switch (_function) do {
        // ---- player
        case "connected": {
            tfar_voice_reconnectDelay = 2.5;
            ["підключено до голосового сервера"] call tfar_voice_fnc_notify; // TODO: 
        };
        case "connect_failed": {
            [format ["не вдалося підключитися: %1", _args param [0, ""]]] call tfar_voice_fnc_notify; // TODO: 
            call tfar_voice_fnc_scheduleReconnect;
        };
        case "disconnected": {
            [format ["з'єднання втрачено: %1", _args param [0, ""]]] call tfar_voice_fnc_notify; // TODO: 
            call tfar_voice_fnc_scheduleReconnect;
        };
        // ---- server
        case "authority_connected": {
            tfar_voice_serverReady = true;
            tfar_voice_serverAddress = _args param [1, ""];
            diag_log format ["[TFAR Voice] voice server ready, players connect to %1", tfar_voice_serverAddress];
            {
                ["authority:token", [_x]] call tfar_voice_fnc_ext;
            } forEach (keys (missionNamespace getVariable ["tfar_voice_tokenOwners", createHashMap]));
        };
        case "authority_failed";
        case "authority_disconnected": {
            tfar_voice_serverReady = false;
            diag_log format ["[TFAR Voice] ERROR: voice server: %1", _args param [0, ""]];
            [{call tfar_voice_fnc_startServer}, [], 10] call CBA_fnc_waitAndExecute;
        };
        case "token": {
            _args params ["_uid", "_token", "_address", "_fingerprint"];
            private _owners = missionNamespace getVariable ["tfar_voice_tokenOwners", createHashMap];
            private _owner = _owners getOrDefault [_uid, -1];
            _owners deleteAt _uid;
            if (_owner > 0) then {
                ["tfar_voice_token", [_token, _address, _fingerprint], _owner] call CBA_fnc_ownerEvent;
            };
        };
        case "token_failed": {
            diag_log format ["[TFAR Voice] token for %1 failed: %2", _args param [0, ""], _args param [1, ""]];
        };
    };
}];

// ---- server side
tfar_voice_fnc_startServer = {
    if (!isServer || {!isMultiplayer}) exitWith {};
    if ((["init"] call tfar_voice_fnc_ext) isEqualTo "") exitWith {
        diag_log "[TFAR Voice] ERROR: tfar_voice_x64 extension could not be loaded on the server";
    };
    private _port = parseNumber (missionNamespace getVariable ["tfar_voice_port", "9987"]);
    private _address = missionNamespace getVariable ["tfar_voice_address", ""];
    ["server:start", [_port, _address]] call tfar_voice_fnc_ext;
};

if (isServer) then {
    tfar_voice_serverReady = false;
    tfar_voice_tokenOwners = createHashMap;
    ["tfar_voice_requestToken", {
        params ["_uid", "_owner"];
        private _user = (allUsers apply {getUserInfo _x}) select {(_x select 1) == _owner};
        if (_user isEqualTo [] || {((_user select 0) select 2) != _uid}) exitWith {
            diag_log format ["[TFAR Voice] token request from %1 with wrong uid %2", _owner, _uid];
        };
        tfar_voice_tokenOwners set [_uid, _owner];
        if (tfar_voice_serverReady) then {
            ["authority:token", [_uid]] call tfar_voice_fnc_ext;
        };
    }] call CBA_fnc_addEventHandler;

    addMissionEventHandler ["PlayerDisconnected", {
        params ["", "_uid"];
        if (tfar_voice_serverReady && {_uid != ""}) then {
            ["authority:remove", [_uid]] call tfar_voice_fnc_ext;
        };
    }];
};

// ---- settings
private _category = ["TFAR Voice", "Голос"];
[
    "tfar_voice_address", "EDITBOX",
    ["Публічна адреса сервера", "IP або домен, за яким гравці підключаються до голосового сервера (порт можна дописати через двокрапку). Обов'язково для виділеного сервера."], // TODO: 
    ["TFAR Voice", "Сервер"], "", 1, {}, true // TODO: 
] call CBA_fnc_addSetting;
[
    "tfar_voice_port", "EDITBOX",
    ["UDP-порт", "Порт голосового сервера. Його треба відкрити на сервері (UDP)."], // TODO: 
    ["TFAR Voice", "Сервер"], "9987", 1, {}, true // TODO: 
] call CBA_fnc_addSetting;
[
    "tfar_voice_quality", "LIST",
    ["Якість голосу", "Бітрейт Opus для всіх гравців."], // TODO: 
    ["TFAR Voice", "Сервер"], [[0, 1, 2, 3], ["Низька (24 кбіт/с)", "Стандартна (32 кбіт/с)", "Висока (40 кбіт/с)", "Найвища (56 кбіт/с)"], 2], 1, // TODO: 
    {call tfar_voice_fnc_applySettings}
] call CBA_fnc_addSetting;

if (hasInterface) then {
    tfar_voice_initialized = (["init"] call tfar_voice_fnc_ext) isNotEqualTo "";

    private _devices = if (tfar_voice_initialized) then {parseSimpleArray (["audio:devices"] call tfar_voice_fnc_ext)} else {[[], []]};
    _devices params [["_inputs", []], ["_outputs", []]];
    private _list = {
        params ["_devs"];
        [[""] + (_devs apply {_x select 0}), ["За замовчуванням (Windows)"] + (_devs apply {_x select 1}), 0] // TODO: 
    };

    [
        "tfar_voice_mode", "LIST", ["Режим мікрофона", "Активація голосом або тільки за клавішею (Push-to-talk)."], // TODO: 
        _category, [["vad", "ptt"], ["Активація голосом", "Push-to-talk"], 0], 0, {call tfar_voice_fnc_applySettings} // TODO: 
    ] call CBA_fnc_addSetting;
    [
        "tfar_voice_vadThreshold", "SLIDER", ["Поріг активації (dB)", "Нижче значення: чутливіший мікрофон. Звичайна мова: від -30 до -10 dB."], // TODO: 
        _category, [-70, -10, -45, 0], 0, {call tfar_voice_fnc_applySettings}
    ] call CBA_fnc_addSetting;
    [
        "tfar_voice_noiseSuppression", "CHECKBOX", ["Шумозаглушення", "Прибирає фоновий шум (вентилятори, клавіатуру) з того, що чують інші."], // TODO: 
        _category, true, 0, {call tfar_voice_fnc_applySettings}
    ] call CBA_fnc_addSetting;
    [
        "tfar_voice_speechDetection", "CHECKBOX", ["Розпізнавання мови", "Активація голосом спрацьовує тільки на мову, а не на будь-який гучний звук."], // TODO: 
        _category, true, 0, {call tfar_voice_fnc_applySettings}
    ] call CBA_fnc_addSetting;
    [
        "tfar_voice_agc", "CHECKBOX", ["Автогучність мікрофона", "Вирівнює гучність вашого голосу."], // TODO: 
        _category, true, 0, {call tfar_voice_fnc_applySettings}
    ] call CBA_fnc_addSetting;
    [
        "tfar_voice_input", "LIST", ["Мікрофон", "Пристрій запису."], // TODO: 
        _category, [_inputs] call _list, 0, {call tfar_voice_fnc_applySettings}
    ] call CBA_fnc_addSetting;
    [
        "tfar_voice_output", "LIST", ["Навушники / динаміки", "Пристрій відтворення."], // TODO: 
        _category, [_outputs] call _list, 0, {call tfar_voice_fnc_applySettings}
    ] call CBA_fnc_addSetting;

    [
        "TFAR Voice", "tfar_voice_ptt", ["Пряма мова (Push-to-talk)", "Затисніть, щоб говорити голосом поруч (у режимі Push-to-talk або завжди)."], // TODO: 
        {["vox:ptt", [true]] call tfar_voice_fnc_ext; false},
        {["vox:ptt", [false]] call tfar_voice_fnc_ext; false},
        [0, [false, false, false]]
    ] call CBA_fnc_addKeybind;
    [
        "TFAR Voice", "tfar_voice_mute", ["Вимкнути мікрофон", "Перемикає мікрофон."], // TODO: 
        {
            tfar_voice_muted = !(missionNamespace getVariable ["tfar_voice_muted", false]);
            ["vox:mute", [tfar_voice_muted]] call tfar_voice_fnc_ext;
            [["мікрофон увімкнено", "мікрофон вимкнено"] select tfar_voice_muted] call tfar_voice_fnc_notify; // TODO: 
            true
        },
        {false},
        [0, [false, false, false]]
    ] call CBA_fnc_addKeybind;
    [
        "TFAR Voice", "tfar_voice_status", ["Стан голосового зв'язку", "Показує підключення, пінг і рівень мікрофона."], // TODO: 
        {call tfar_voice_fnc_status; true},
        {false},
        [0, [false, false, false]]
    ] call CBA_fnc_addKeybind;

    ["tfar_voice_token", {
        params ["_token", "_address", "_fingerprint"];
        if (_token isEqualTo "") exitWith {};
        ["voice:connect", [_address, _token, _fingerprint]] call tfar_voice_fnc_ext;
    }] call CBA_fnc_addEventHandler;
};
