/*
    Caches TFAR functions rewritten to call the "tfar_voice" extension instead of
    "task_force_radio_pipe" (TeamSpeak). CBA_fnc_compileFunction then uses the cached version.

    Arguments: [[functionName, file], ...]
*/
params ["_list"];

private _fnc_replace = {
    params ["_text", "_from", "_to"];
    private _out = "";
    private _len = count _from;
    private _i = _text find _from;
    while {_i >= 0} do {
        _out = _out + (_text select [0, _i]) + _to;
        _text = _text select [_i + _len];
        _i = _text find _from;
    };
    _out + _text
};

{
    _x params ["_name", "_file"];
    if (isNil {uiNamespace getVariable _name}) then {
        private _src = preprocessFileLineNumbers _file;
        if (_src isEqualTo "") then {
            diag_log format ["[TFAR Voice] ERROR: cannot read %1 (%2)", _file, _name];
        } else {
            private _patched = [_src, """task_force_radio_pipe""", """tfar_voice"""] call _fnc_replace;
            if (_patched isEqualTo _src) then {
                diag_log format ["[TFAR Voice] WARNING: %1 does not call task_force_radio_pipe", _name];
            };
            uiNamespace setVariable [_name, compileFinal _patched];
        };
    };
} forEach _list;
