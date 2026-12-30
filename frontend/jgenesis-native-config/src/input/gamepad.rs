mod standard;

use crate::input::InputAppConfig;
use crate::input::gamepad::standard::StandardGamepad;
use crate::input::mappings::{GenesisInputMapping, SmsGgInputMapping};
use sdl3::joystick::Joystick;
use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter};
use std::str::FromStr;
use std::sync::LazyLock;

/// Identifies a gamepad model by its SDL GUID. For a USB gamepad, the GUID includes the USB IDs, the
/// version, and a checksum of the device name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct GamepadGuid([u8; 16]);

impl GamepadGuid {
    #[must_use]
    pub fn of(joystick: &Joystick) -> Self {
        Self(joystick.guid().raw().data)
    }
}

impl Display for GamepadGuid {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl From<GamepadGuid> for String {
    fn from(value: GamepadGuid) -> Self {
        value.to_string()
    }
}

impl FromStr for GamepadGuid {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.len() != 32 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("Invalid gamepad GUID: '{s}'"));
        }

        u128::from_str_radix(s, 16)
            .map(|value| Self(value.to_be_bytes()))
            .map_err(|err| format!("Invalid gamepad GUID '{s}': {err}"))
    }
}

impl TryFrom<String> for GamepadGuid {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

/// Input mappings for one gamepad model.
///
/// Mappings use gamepad index 0 and player 1. The index and the player of the connected gamepad
/// replace these values when the profile is applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GamepadProfile {
    pub guid: GamepadGuid,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub smsgg: SmsGgInputMapping,
    #[serde(default)]
    pub genesis: GenesisInputMapping,
    /// Whether the left stick controls the directions, in addition to the mapped inputs
    #[serde(default)]
    pub left_stick_dpad: bool,
}

impl GamepadProfile {
    fn new(guid: GamepadGuid) -> Self {
        Self {
            guid,
            name: String::new(),
            smsgg: SmsGgInputMapping::default(),
            genesis: GenesisInputMapping::default(),
            left_stick_dpad: false,
        }
    }

    /// Returns the built-in profile if there is one. Otherwise, returns a profile for the layout
    /// that SDL knows for the gamepad, or an empty profile if SDL does not know the gamepad.
    #[must_use]
    pub fn default_for(guid: GamepadGuid) -> Self {
        built_in_profiles()
            .iter()
            .find(|profile| profile.guid == guid)
            .cloned()
            .or_else(|| {
                StandardGamepad::from_sdl(guid).map(|gamepad| Self::standard(guid, &gamepad))
            })
            .unwrap_or_else(|| Self::new(guid))
    }

    fn standard(guid: GamepadGuid, gamepad: &StandardGamepad) -> Self {
        Self {
            smsgg: gamepad.smsgg(),
            genesis: gamepad.genesis(),
            left_stick_dpad: gamepad.left_stick().is_some(),
            ..Self::new(guid)
        }
    }

    /// Returns a profile that maps only the directions, to the left stick. Returns `None` if SDL
    /// does not know a left stick for the gamepad, or if the default mapping already uses it.
    #[must_use]
    pub fn left_stick_for(guid: GamepadGuid) -> Option<Self> {
        let (smsgg, genesis) = StandardGamepad::from_sdl(guid)?.left_stick()?;
        Some(Self { smsgg, genesis, ..Self::new(guid) })
    }

    fn same_mappings(&self, other: &Self) -> bool {
        self.smsgg == other.smsgg
            && self.genesis == other.genesis
            && self.left_stick_dpad == other.left_stick_dpad
    }
}

#[derive(Deserialize)]
struct BuiltInProfiles {
    gamepad_profiles: Vec<GamepadProfile>,
}

fn built_in_profiles() -> &'static [GamepadProfile] {
    static PROFILES: LazyLock<Vec<GamepadProfile>> = LazyLock::new(|| {
        toml::from_str::<BuiltInProfiles>(include_str!("gamepad_profiles.toml"))
            .map(|profiles| profiles.gamepad_profiles)
            .unwrap_or_else(|err| {
                log::error!("Error deserializing built-in gamepad profiles: {err}");
                vec![]
            })
    });

    &PROFILES
}

impl InputAppConfig {
    /// Returns the user's profile for the gamepad. If there is none, creates it from
    /// [`GamepadProfile::default_for`].
    #[allow(clippy::missing_panics_doc)]
    pub fn gamepad_profile_mut(&mut self, guid: GamepadGuid) -> &mut GamepadProfile {
        let idx = self.gamepad_profiles.iter().position(|profile| profile.guid == guid);
        let idx = idx.unwrap_or_else(|| {
            self.gamepad_profiles.push(GamepadProfile::default_for(guid));
            self.gamepad_profiles.len() - 1
        });

        &mut self.gamepad_profiles[idx]
    }

    /// Removes the user's profile for the gamepad if it has the same mappings as
    /// [`GamepadProfile::default_for`]. The gamepad must be connected, because SDL can lack the
    /// layout of a disconnected gamepad.
    pub fn remove_unmodified_gamepad_profile(&mut self, guid: GamepadGuid) {
        self.gamepad_profiles.retain(|profile| {
            profile.guid != guid || !profile.same_mappings(&GamepadProfile::default_for(guid))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppConfig;
    use crate::input::{GamepadAction, GenericInput};
    use jgenesis_common::input::Player;
    use std::collections::HashSet;

    const UNKNOWN_GUID: &str = "03000000112200003344000055660000";

    fn button(idx: u8) -> Vec<GenericInput> {
        vec![GenericInput::Gamepad { gamepad_idx: 0, action: GamepadAction::Button(idx) }]
    }

    #[test]
    fn built_in_profiles_are_valid() {
        let parsed: BuiltInProfiles =
            toml::from_str(include_str!("gamepad_profiles.toml")).unwrap();
        assert_ne!(parsed.gamepad_profiles, vec![]);

        let guids: HashSet<_> = parsed.gamepad_profiles.iter().map(|p| p.guid).collect();
        assert_eq!(guids.len(), parsed.gamepad_profiles.len(), "duplicate GUID");

        for profile in &parsed.gamepad_profiles {
            assert_ne!(profile.name, "");

            let mut smsgg = vec![];
            profile.smsgg.to_mapping_vec(&mut smsgg);
            let mut genesis = vec![];
            profile.genesis.to_mapping_vec(&mut genesis);

            let mappings = (smsgg.into_iter().map(|((_, player), inputs)| (player, inputs)))
                .chain(genesis.into_iter().map(|((_, player), inputs)| (player, inputs)));
            for (player, inputs) in mappings {
                assert_eq!(player, Player::One);
                for input in inputs {
                    assert!(matches!(input, GenericInput::Gamepad { gamepad_idx: 0, .. }));
                }
            }
        }
    }

    #[test]
    fn guid_string_round_trip() {
        let guid: GamepadGuid = UNKNOWN_GUID.parse().unwrap();
        assert_eq!(guid.to_string(), UNKNOWN_GUID);

        assert!("".parse::<GamepadGuid>().is_err());
        assert!("+3000000112200003344000055660000".parse::<GamepadGuid>().is_err());
    }

    #[test]
    fn unmodified_profiles_are_removed() {
        let unknown = UNKNOWN_GUID.parse().unwrap();
        let built_in = built_in_profiles()[0].guid;

        let mut config = InputAppConfig::default();
        config.gamepad_profile_mut(unknown);
        config.gamepad_profile_mut(built_in);
        assert_eq!(config.gamepad_profiles.len(), 2);

        config.remove_unmodified_gamepad_profile(unknown);
        config.remove_unmodified_gamepad_profile(built_in);
        assert_eq!(config, InputAppConfig::default());
    }

    #[test]
    fn modified_profile_replaces_built_in_and_survives_serialization() {
        let built_in = &built_in_profiles()[0];

        let mut config = AppConfig::default();
        config.input.gamepad_profile_mut(built_in.guid).genesis.p1.a = Some(button(15));
        config.input.remove_unmodified_gamepad_profile(built_in.guid);

        let config: AppConfig = toml::from_str(&toml::to_string_pretty(&config).unwrap()).unwrap();

        let profiles = config.input.gamepad_profiles;
        let matching: Vec<_> = profiles.iter().filter(|p| p.guid == built_in.guid).collect();
        assert_eq!(matching.len(), 1);
        assert_eq!(matching[0].genesis.p1.a, Some(button(15)));
        assert_eq!(matching[0].smsgg, built_in.smsgg);
    }
}
