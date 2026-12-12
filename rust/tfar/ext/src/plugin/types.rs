//! Small types and parsers shared by the plugin port (datatypes.hpp, helpers.cpp, settings.hpp).

pub type V3 = [f32; 3];

pub trait Vec3Ext {
    fn sub(self, o: V3) -> V3;
    fn add(self, o: V3) -> V3;
    fn scale(self, s: f32) -> V3;
    fn dot(self, o: V3) -> f32;
    fn cross(self, o: V3) -> V3;
    fn length(self) -> f32;
    fn length_sqr(self) -> f32;
    fn normalized_opt(self) -> Option<V3>;
    fn normalized(self) -> V3;
    fn is_null(self) -> bool;
    fn distance(self, o: V3) -> f32;
    fn direction_to(self, o: V3) -> V3;
    fn distance_underwater(self, o: V3) -> f32;
    /// Direction3D::toAngle: compass bearing atan2(x, y).
    fn to_angle(self) -> f32;
}

impl Vec3Ext for V3 {
    fn sub(self, o: V3) -> V3 {
        [self[0] - o[0], self[1] - o[1], self[2] - o[2]]
    }
    fn add(self, o: V3) -> V3 {
        [self[0] + o[0], self[1] + o[1], self[2] + o[2]]
    }
    fn scale(self, s: f32) -> V3 {
        [self[0] * s, self[1] * s, self[2] * s]
    }
    fn dot(self, o: V3) -> f32 {
        self[0] * o[0] + self[1] * o[1] + self[2] * o[2]
    }
    fn cross(self, o: V3) -> V3 {
        [
            self[1] * o[2] - self[2] * o[1],
            self[2] * o[0] - self[0] * o[2],
            self[0] * o[1] - self[1] * o[0],
        ]
    }
    fn length(self) -> f32 {
        self.length_sqr().sqrt()
    }
    fn length_sqr(self) -> f32 {
        self.dot(self)
    }
    fn normalized_opt(self) -> Option<V3> {
        let l = self.length();
        (l > 1e-6).then(|| self.scale(1.0 / l))
    }
    fn normalized(self) -> V3 {
        self.normalized_opt().unwrap_or([0.0; 3])
    }
    fn is_null(self) -> bool {
        self == [0.0; 3]
    }
    fn distance(self, o: V3) -> f32 {
        self.sub(o).length()
    }
    fn direction_to(self, o: V3) -> V3 {
        o.sub(self).normalized()
    }
    fn distance_underwater(self, o: V3) -> f32 {
        if self[2] > 0.0 && o[2] > 0.0 {
            return 0.0;
        }
        if self[2] < 0.0 && o[2] < 0.0 {
            return self.distance(o);
        }
        let (min, max) = if self[2] < o[2] { (self, o) } else { (o, self) };
        let diff = max.sub(min);
        if diff[2] == 0.0 {
            return 0.0;
        }
        let to_water = diff.scale(1.0 / (diff[2] / (min[2] * -1.0)));
        let intersect = min.add(to_water);
        if self[2] < 0.0 {
            self.distance(intersect)
        } else {
            o.distance(intersect)
        }
    }
    fn to_angle(self) -> f32 {
        self[0].atan2(self[1])
    }
}

/// helpers::parseArmaNumber (strtof: leading number, 0 on garbage).
#[must_use]
pub fn parse_num(s: &str) -> f32 {
    let s = s.trim_start();
    let bytes = s.as_bytes();
    let mut end = 0;
    let mut seen_digit = false;
    let mut seen_dot = false;
    let mut seen_e = false;
    while end < bytes.len() {
        let c = bytes[end];
        let ok = match c {
            b'0'..=b'9' => {
                seen_digit = true;
                true
            }
            b'+' | b'-' => end == 0 || matches!(bytes[end - 1], b'e' | b'E'),
            b'.' if !seen_dot && !seen_e => {
                seen_dot = true;
                true
            }
            b'e' | b'E' if seen_digit && !seen_e => {
                seen_e = true;
                true
            }
            _ => false,
        };
        if !ok {
            break;
        }
        end += 1;
    }
    let mut t = &s[..end];
    while !t.is_empty() && t.parse::<f32>().is_err() {
        t = &t[..t.len() - 1];
    }
    t.parse().unwrap_or(0.0)
}

#[must_use]
pub fn parse_int(s: &str) -> i32 {
    parse_num(s).round() as i32
}

/// helpers::isTrue
#[must_use]
pub fn is_true(s: &str) -> bool {
    s == "1" || s == "true"
}

/// Vector3D(string): "[x,y,z]" or "x,y,z".
#[must_use]
pub fn parse_v3(s: &str) -> V3 {
    if s.len() < 3 {
        return [0.0; 3];
    }
    let inner = if s.starts_with('[') { &s[1..s.len() - 1] } else { s };
    let parts: Vec<&str> = inner.split(',').collect();
    match parts.len() {
        2 => [parse_num(parts[0]), parse_num(parts[1]), 0.0],
        3 | 4 => [parse_num(parts[0]), parse_num(parts[1]), parse_num(parts[2])],
        _ => [0.0; 3],
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StereoMode {
    #[default]
    Stereo,
    LeftOnly,
    RightOnly,
}

impl StereoMode {
    #[must_use]
    pub fn from_int(i: i32) -> Self {
        match i {
            1 => Self::LeftOnly,
            2 => Self::RightOnly,
            _ => Self::Stereo,
        }
    }
}

/// PTTDelayArguments::subtypes, chosen by string length as the plugin did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subtype {
    DigitalLr,
    Dd,
    Digital,
    Airborne,
    Phone,
    Invalid,
}

impl Subtype {
    #[must_use]
    pub fn parse(s: &str) -> Self {
        match s.len() {
            2 => Self::Dd,
            7 => Self::Digital,
            8 => Self::Airborne,
            10 => Self::DigitalLr,
            5 => Self::Phone,
            _ => Self::Invalid,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct VehicleDescriptor {
    pub name: String,
    pub isolation: f32,
    pub intercom_slot: i32,
}

impl VehicleDescriptor {
    #[must_use]
    pub fn none() -> Self {
        Self {
            name: String::new(),
            isolation: 0.0,
            intercom_slot: -1,
        }
    }

    /// "netId\x10isolation\x10intercomSlot[\x10velocity]" or "no". Returns the velocity too.
    #[must_use]
    pub fn parse(s: &str) -> Option<(Self, V3)> {
        if s == "no" {
            return Some((
                Self {
                    name: "no".into(),
                    isolation: 0.0,
                    intercom_slot: -1,
                },
                [0.0; 3],
            ));
        }
        let split: Vec<&str> = s.split('\x10').collect();
        if split.len() < 3 {
            return None;
        }
        let isolation = if split[1] == "turnout" { 0.0 } else { parse_num(split[1]) };
        let velocity = if split.len() > 3 { parse_v3(split[3]) } else { [0.0; 3] };
        Some((
            Self {
                name: split[0].to_string(),
                isolation,
                intercom_slot: parse_int(split[2]),
            },
            velocity,
        ))
    }
}

/// The plugin settings the mod sends with SETCFG (settings.hpp).
#[derive(Debug, Clone)]
pub struct Settings {
    pub full_duplex: bool,
    pub addon_version: String,
    pub serious_channel_name: String,
    pub intercom_volume: f32,
    pub intercom_enabled: bool,
    pub plugin_timeout: f32,
    pub headset_lowered: bool,
    pub spectator_not_hear_enemies: bool,
    pub spectator_can_hear_friendlies: bool,
    pub tangent_release_delay: f32,
    pub intercom_ducking: f32,
    pub object_interception_strength: f32,
    pub voice_cone: bool,
    pub disable_automatic_mute: bool,
    pub mute_spectators: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            full_duplex: true,
            addon_version: "unknown".into(),
            serious_channel_name: String::new(),
            intercom_volume: 0.1,
            intercom_enabled: true,
            plugin_timeout: 4.0,
            headset_lowered: false,
            spectator_not_hear_enemies: false,
            spectator_can_hear_friendlies: true,
            tangent_release_delay: 0.0,
            intercom_ducking: 0.2,
            object_interception_strength: 400.0,
            voice_cone: true,
            disable_automatic_mute: false,
            mute_spectators: false,
        }
    }
}

const SETTING_NAMES: [&str; 20] = [
    "full_duplex",
    "addon_version",
    "serious_channelName",
    "serious_channelPassword",
    "intercomVolume",
    "intercomEnabled",
    "pluginTimeout",
    "headsetLowered",
    "spectatorNotHearEnemies",
    "spectatorCanHearFriendlies",
    "tangentReleaseDelay",
    "moveWhileTabbedOut",
    "intercomDucking",
    "minimumPluginVersion",
    "objectInterceptionStrength",
    "voiceCone",
    "allowDebugging",
    "noAutomoveSpectator",
    "disableAutomaticMute",
    "muteSpectators",
];

impl Settings {
    /// Setting::_from_string: case-insensitive prefix match in declaration order.
    fn lookup(key: &str) -> Option<&'static str> {
        SETTING_NAMES.iter().copied().find(|name| {
            key.len() >= name.len() && key[..name.len()].eq_ignore_ascii_case(name)
        })
    }

    /// SETCFG key value [type]. Returns false for an unknown key.
    pub fn set(&mut self, key: &str, value: &str, ty: Option<&str>) -> bool {
        let Some(name) = Self::lookup(key) else {
            return false;
        };
        let value = if ty.is_none() { "" } else { value };
        let as_bool = |cur: bool| -> bool {
            if value.eq_ignore_ascii_case("true") || value == "1" {
                true
            } else if value.eq_ignore_ascii_case("false") || value == "0" {
                false
            } else {
                cur
            }
        };
        let as_f32 = |cur: f32| -> f32 {
            if value.trim().is_empty() {
                cur
            } else {
                let v = parse_num(value);
                if v == 0.0 && !value.trim_start().starts_with(['0', '-', '+', '.']) { cur } else { v }
            }
        };
        match name {
            "full_duplex" => self.full_duplex = as_bool(self.full_duplex),
            "addon_version" => self.addon_version = value.to_string(),
            "serious_channelName" => self.serious_channel_name = value.to_string(),
            "intercomVolume" => self.intercom_volume = as_f32(self.intercom_volume),
            "intercomEnabled" => self.intercom_enabled = as_bool(self.intercom_enabled),
            "pluginTimeout" => self.plugin_timeout = as_f32(self.plugin_timeout),
            "headsetLowered" => self.headset_lowered = as_bool(self.headset_lowered),
            "spectatorNotHearEnemies" => {
                self.spectator_not_hear_enemies = as_bool(self.spectator_not_hear_enemies);
            }
            "spectatorCanHearFriendlies" => {
                self.spectator_can_hear_friendlies = as_bool(self.spectator_can_hear_friendlies);
            }
            "tangentReleaseDelay" => self.tangent_release_delay = as_f32(self.tangent_release_delay),
            "intercomDucking" => self.intercom_ducking = as_f32(self.intercom_ducking),
            "objectInterceptionStrength" => {
                self.object_interception_strength = as_f32(self.object_interception_strength);
            }
            "voiceCone" => self.voice_cone = as_bool(self.voice_cone),
            "disableAutomaticMute" => self.disable_automatic_mute = as_bool(self.disable_automatic_mute),
            "muteSpectators" => self.mute_spectators = as_bool(self.mute_spectators),
            _ => {}
        }
        true
    }
}

/// helpers::convertNickname: leading/trailing spaces become underscores.
#[must_use]
pub fn convert_nickname(n: &str) -> String {
    if !n.starts_with(' ') && !n.ends_with(' ') {
        return n.to_string();
    }
    let lead = n.len() - n.trim_start_matches(' ').len();
    let trail = n.len() - n.trim_end_matches(' ').len();
    if lead == n.len() {
        return "_".repeat(n.len());
    }
    format!("{}{}{}", "_".repeat(lead), &n[lead..n.len() - trail], "_".repeat(trail))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        assert_eq!(parse_num("12.5"), 12.5);
        assert_eq!(parse_num("-3e2x"), -300.0);
        assert_eq!(parse_num("abc"), 0.0);
        assert_eq!(parse_v3("[1,2,3]"), [1.0, 2.0, 3.0]);
    }

    #[test]
    fn subtypes() {
        assert_eq!(Subtype::parse("digital_lr"), Subtype::DigitalLr);
        assert_eq!(Subtype::parse("digital"), Subtype::Digital);
        assert_eq!(Subtype::parse("airborne"), Subtype::Airborne);
    }

    #[test]
    fn settings_prefix() {
        let mut s = Settings::default();
        assert!(s.set("full_duplex", "false", Some("BOOL")));
        assert!(!s.full_duplex);
        assert!(s.set("intercomVolume", "0.5", Some("SCALAR")));
        assert_eq!(s.intercom_volume, 0.5);
        assert!(!s.set("nonsense", "1", Some("SCALAR")));
    }

    #[test]
    fn nicknames() {
        assert_eq!(convert_nickname(" a "), "_a_");
        assert_eq!(convert_nickname("ab"), "ab");
    }
}
