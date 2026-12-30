//! Default mappings for gamepads whose layout SDL knows.

use crate::input::gamepad::GamepadGuid;
use crate::input::mappings::{
    GenesisControllerMapping, GenesisInputMapping, SmsGgControllerMapping, SmsGgInputMapping,
};
use crate::input::{AxisDirection, GamepadAction, GenericInput, HatDirection};
use sdl3::sys::gamepad::SDL_GetGamepadMappingForGUID;
use sdl3::sys::guid::SDL_GUID;
use sdl3::sys::init::{SDL_INIT_GAMEPAD, SDL_WasInit};
use sdl3::sys::stdinc::SDL_free;
use std::collections::HashMap;
use std::ffi::CStr;

type Input = Option<Vec<GenericInput>>;

/// Physical inputs of a gamepad, by their position on a standard controller.
pub struct StandardGamepad {
    /// Raw input for each SDL gamepad element, e.g. `dpup` to `h0.1`
    bindings: HashMap<String, String>,
}

#[derive(Clone, PartialEq)]
struct Directions {
    up: Input,
    left: Input,
    right: Input,
    down: Input,
}

impl StandardGamepad {
    /// Returns `None` if SDL does not know the layout of the gamepad, or if SDL's gamepad subsystem
    /// is not initialized.
    pub fn from_sdl(guid: GamepadGuid) -> Option<Self> {
        // SAFETY: SDL_WasInit must not run at the same time as subsystem initialization or shutdown.
        // Callers run on the main thread, which also initializes and shuts down the subsystem.
        if unsafe { SDL_WasInit(SDL_INIT_GAMEPAD) } != SDL_INIT_GAMEPAD {
            return None;
        }

        // SAFETY: SDL allows calls from any thread. The returned string is null or a valid C string
        // that the caller owns and must free.
        let mapping = unsafe {
            let ptr = SDL_GetGamepadMappingForGUID(SDL_GUID { data: guid.0 });
            if ptr.is_null() {
                return None;
            }

            let mapping = CStr::from_ptr(ptr).to_string_lossy().into_owned();
            SDL_free(ptr.cast());
            mapping
        };

        Some(Self::parse(&mapping))
    }

    /// Parses an SDL gamepad mapping string: `guid,name,element:input,element:input,...`
    fn parse(mapping: &str) -> Self {
        let bindings = mapping
            .split(',')
            .skip(2)
            .filter_map(|field| field.split_once(':'))
            .map(|(element, input)| (element.to_owned(), input.to_owned()))
            .collect();

        Self { bindings }
    }

    pub fn smsgg(&self) -> SmsGgInputMapping {
        SmsGgInputMapping {
            p1: SmsGgControllerMapping {
                button1: self.input("a"),
                button2: self.input("b"),
                ..self.main_directions().smsgg()
            },
            pause: self.input("start"),
            ..SmsGgInputMapping::default()
        }
    }

    pub fn genesis(&self) -> GenesisInputMapping {
        GenesisInputMapping {
            p1: GenesisControllerMapping {
                a: self.input("x"),
                b: self.input("a"),
                c: self.input("b"),
                x: self.input("leftshoulder"),
                y: self.input("y"),
                z: self.input("rightshoulder"),
                start: self.input("start"),
                mode: self.input("back"),
                ..self.main_directions().genesis()
            },
            ..GenesisInputMapping::default()
        }
    }

    /// SMS/GG and Genesis mappings with only the directions, assigned to the left stick. Returns
    /// `None` if the gamepad has no left stick, or if the main mappings already use it.
    pub fn left_stick(&self) -> Option<(SmsGgInputMapping, GenesisInputMapping)> {
        let directions = self.left_stick_directions();
        if directions.up.is_none() || directions == self.main_directions() {
            return None;
        }

        Some((
            SmsGgInputMapping { p1: directions.clone().smsgg(), ..SmsGgInputMapping::default() },
            GenesisInputMapping { p1: directions.genesis(), ..GenesisInputMapping::default() },
        ))
    }

    /// The D-pad, or the left stick if the gamepad has no D-pad.
    fn main_directions(&self) -> Directions {
        if self.input("dpup").is_some() {
            return Directions {
                up: self.input("dpup"),
                left: self.input("dpleft"),
                right: self.input("dpright"),
                down: self.input("dpdown"),
            };
        }

        // Some gamepads have both half-axis and full-axis inputs for the left stick, and send only
        // one of them, depending on the mode. `left_stick_directions` covers the full-axis inputs.
        Directions::from_fn(|element, direction| {
            self.half_axis_input(element, direction)
                .or_else(|| self.full_axis_input(element, direction))
        })
    }

    fn left_stick_directions(&self) -> Directions {
        Directions::from_fn(|element, direction| {
            self.full_axis_input(element, direction)
                .or_else(|| self.half_axis_input(element, direction))
        })
    }

    fn input(&self, element: &str) -> Input {
        parse_input(self.bindings.get(element)?).map(gamepad_input)
    }

    fn half_axis_input(&self, element: &str, direction: AxisDirection) -> Input {
        let sign = match direction {
            AxisDirection::Positive => '+',
            AxisDirection::Negative => '-',
        };
        self.input(&format!("{sign}{element}"))
    }

    fn full_axis_input(&self, element: &str, direction: AxisDirection) -> Input {
        let axis = self.bindings.get(element)?.strip_prefix('a')?;
        let (axis, direction) = match axis.strip_suffix('~') {
            Some(axis) => (axis, direction.inverse()),
            None => (axis, direction),
        };
        Some(gamepad_input(GamepadAction::Axis(axis.parse().ok()?, direction)))
    }
}

impl Directions {
    /// Calls `f` with the SDL element and the axis direction for each direction of the left stick.
    fn from_fn(f: impl Fn(&str, AxisDirection) -> Input) -> Self {
        Self {
            up: f("lefty", AxisDirection::Negative),
            left: f("leftx", AxisDirection::Negative),
            right: f("leftx", AxisDirection::Positive),
            down: f("lefty", AxisDirection::Positive),
        }
    }

    fn smsgg(self) -> SmsGgControllerMapping {
        SmsGgControllerMapping {
            up: self.up,
            left: self.left,
            right: self.right,
            down: self.down,
            ..SmsGgControllerMapping::default()
        }
    }

    fn genesis(self) -> GenesisControllerMapping {
        GenesisControllerMapping {
            up: self.up,
            left: self.left,
            right: self.right,
            down: self.down,
            ..GenesisControllerMapping::default()
        }
    }
}

fn gamepad_input(action: GamepadAction) -> Vec<GenericInput> {
    vec![GenericInput::Gamepad { gamepad_idx: 0, action }]
}

/// Parses an input that acts as a button: `b0` (button), `h0.1` (hat), or `a0`, `+a0`, `-a0`, `a0~`
/// (axis).
fn parse_input(input: &str) -> Option<GamepadAction> {
    if let Some(button) = input.strip_prefix('b') {
        return button.parse().ok().map(GamepadAction::Button);
    }

    if let Some(hat) = input.strip_prefix('h') {
        let (hat, mask) = hat.split_once('.')?;
        let direction = match mask {
            "1" => HatDirection::Up,
            "2" => HatDirection::Right,
            "4" => HatDirection::Down,
            "8" => HatDirection::Left,
            _ => return None,
        };
        return Some(GamepadAction::Hat(hat.parse().ok()?, direction));
    }

    let (axis, direction) = match input.strip_prefix('-') {
        Some(axis) => (axis, AxisDirection::Negative),
        None => (input.strip_prefix('+').unwrap_or(input), AxisDirection::Positive),
    };
    let axis = axis.strip_prefix('a')?;
    let (axis, direction) = match axis.strip_suffix('~') {
        Some(axis) => (axis, direction.inverse()),
        None => (axis, direction),
    };
    Some(GamepadAction::Axis(axis.parse().ok()?, direction))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(s: &str) -> Input {
        s.parse().ok().map(gamepad_input)
    }

    #[test]
    fn standard_layout() {
        let gamepad = StandardGamepad::parse(
            "03000000112200003344000055660000,Pad,a:b0,b:b1,back:b4,dpdown:h0.4,dpleft:h0.8,\
             dpright:h0.2,dpup:h0.1,leftshoulder:b9,leftx:a0,lefty:a1~,rightshoulder:+a5,start:b6,\
             x:b2,y:b3,platform:macOS,",
        );

        let genesis = gamepad.genesis().p1;
        assert_eq!(genesis.up, action("Hat 0 Up"));
        assert_eq!(genesis.left, action("Hat 0 Left"));
        assert_eq!(genesis.right, action("Hat 0 Right"));
        assert_eq!(genesis.down, action("Hat 0 Down"));
        assert_eq!(genesis.a, action("Button 2"));
        assert_eq!(genesis.b, action("Button 0"));
        assert_eq!(genesis.c, action("Button 1"));
        assert_eq!(genesis.x, action("Button 9"));
        assert_eq!(genesis.y, action("Button 3"));
        assert_eq!(genesis.z, action("Axis 5 +"));
        assert_eq!(genesis.start, action("Button 6"));
        assert_eq!(genesis.mode, action("Button 4"));

        let smsgg = gamepad.smsgg();
        assert_eq!(smsgg.p1.up, action("Hat 0 Up"));
        assert_eq!(smsgg.p1.button1, action("Button 0"));
        assert_eq!(smsgg.p1.button2, action("Button 1"));
        assert_eq!(smsgg.pause, action("Button 6"));

        let (smsgg, genesis) = gamepad.left_stick().unwrap();
        assert_eq!(smsgg.p1.left, action("Axis 0 -"));
        assert_eq!(genesis.p1.right, action("Axis 0 +"));
        assert_eq!(genesis.p1.up, action("Axis 1 +"));
        assert_eq!(genesis.p1.down, action("Axis 1 -"));
        assert_eq!(genesis.p1.a, None);
    }

    #[test]
    fn stick_replaces_missing_dpad() {
        let gamepad = StandardGamepad::parse("guid,Pad,a:b0,-leftx:b5,+leftx:b6,lefty:a1,");

        let genesis = gamepad.genesis().p1;
        assert_eq!(genesis.left, action("Button 5"));
        assert_eq!(genesis.right, action("Button 6"));
        assert_eq!(genesis.up, action("Axis 1 -"));
        assert_eq!(genesis.start, None);
        assert!(gamepad.left_stick().is_none());
    }

    #[test]
    fn dpad_reported_as_hat_or_stick() {
        let gamepad = StandardGamepad::parse(
            "guid,Pad,+leftx:h0.2,+lefty:h0.4,-leftx:h0.8,-lefty:h0.1,leftx:a0,lefty:a1,",
        );

        let genesis = gamepad.genesis().p1;
        assert_eq!(genesis.up, action("Hat 0 Up"));
        assert_eq!(genesis.right, action("Hat 0 Right"));

        let (_, stick) = gamepad.left_stick().unwrap();
        assert_eq!(stick.p1.up, action("Axis 1 -"));
        assert_eq!(stick.p1.right, action("Axis 0 +"));
    }

    #[test]
    fn missing_or_invalid_inputs_are_unmapped() {
        let gamepad = StandardGamepad::parse("guid,Pad,a:,b:b999,x:h0.3,y:q1,dpup:b1,start");
        assert!(gamepad.left_stick().is_none());

        let genesis = gamepad.genesis().p1;
        for input in [genesis.a, genesis.b, genesis.c, genesis.y, genesis.start, genesis.left] {
            assert_eq!(input, None);
        }
    }
}
