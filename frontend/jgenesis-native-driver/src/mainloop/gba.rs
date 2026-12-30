use crate::config::{CommonConfig, GameBoyAdvanceConfig};
use crate::mainloop::create::{CreatableEmulator, ReadInputResult, convert_genesis_mappings};
use crate::mainloop::{CreatedEmulator, NativeDebugFn, create, file_name_no_ext};
use crate::{NativeEmulator, NativeEmulatorError, NativeEmulatorResult, extensions};
use gba_config::{GbaButton, GbaInputs, SolarSensorState};
use gba_core::api::GameBoyAdvanceEmulator;
use genesis_config::GenesisButton;
use jgenesis_common::frontend::SaveWriter;
use jgenesis_common::input::Player;
use jgenesis_native_config::input::gamepad::GamepadProfile;
use jgenesis_native_config::input::mappings::ButtonMappingVec;
use std::fs;

pub type NativeGbaEmulator = NativeEmulator<GameBoyAdvanceEmulator>;

impl CreatableEmulator for GameBoyAdvanceEmulator {
    type NativeConfig = GameBoyAdvanceConfig;
    type CreateInput = Vec<u8>;

    fn read_create_input(
        config: &Self::NativeConfig,
    ) -> NativeEmulatorResult<ReadInputResult<Self::CreateInput>> {
        create::read_rom_file(
            &config.common.rom_file_path,
            extensions::GAME_BOY_ADVANCE,
            config.common.apply_patches,
        )
    }

    fn create(
        input: ReadInputResult<Self::CreateInput>,
        config: &Self::NativeConfig,
        save_writer: &mut impl SaveWriter,
    ) -> NativeEmulatorResult<CreatedEmulator<Self>> {
        let Some(bios_path) = &config.bios_path else {
            return Err(NativeEmulatorError::GbaNoBios);
        };

        let bios_rom = fs::read(bios_path).map_err(NativeEmulatorError::GbaBiosLoad)?;

        let emulator = GameBoyAdvanceEmulator::create(
            input.input,
            bios_rom,
            config.emulator_config,
            save_writer,
        )?;

        let rom_title = file_name_no_ext(&input.rom_path)?;
        let window_title = format!("gba - {rom_title}");

        Ok(CreatedEmulator { emulator, window_title })
    }

    fn common_config(config: &Self::NativeConfig) -> &CommonConfig {
        &config.common
    }

    fn emulator_config(config: &Self::NativeConfig) -> &Self::Config {
        &config.emulator_config
    }

    fn reload_native_config(
        emulator: &mut NativeEmulator<Self>,
        config: &Self::NativeConfig,
    ) -> NativeEmulatorResult<()> {
        emulator.inputs.solar = SolarSensorState {
            brightness: emulator.inputs.solar.brightness,
            ..new_solar_state(config)
        };

        Ok(())
    }

    fn initial_inputs(config: &Self::NativeConfig) -> Self::Inputs {
        GbaInputs { solar: new_solar_state(config), ..GbaInputs::default() }
    }

    fn input_mappings(config: &Self::NativeConfig) -> ButtonMappingVec<'_, Self::Button> {
        config.inputs.to_mapping_vec()
    }

    fn turbo_input_mappings(config: &Self::NativeConfig) -> ButtonMappingVec<'_, Self::Button> {
        config.inputs.to_turbo_mapping_vec()
    }

    fn gamepad_profile_mappings(
        profile: &GamepadProfile,
        _player: Player,
    ) -> (ButtonMappingVec<'_, Self::Button>, ButtonMappingVec<'_, Self::Button>) {
        // All gamepads control the same buttons
        convert_genesis_mappings(profile, Player::One, |button| {
            Some(match button {
                GenesisButton::Up => GbaButton::Up,
                GenesisButton::Left => GbaButton::Left,
                GenesisButton::Right => GbaButton::Right,
                GenesisButton::Down => GbaButton::Down,
                GenesisButton::B => GbaButton::B,
                GenesisButton::C => GbaButton::A,
                GenesisButton::X => GbaButton::L,
                GenesisButton::Z => GbaButton::R,
                GenesisButton::Start => GbaButton::Start,
                GenesisButton::Mode => GbaButton::Select,
                _ => return None,
            })
        })
    }

    fn debug_fn() -> Option<NativeDebugFn<Self>> {
        Some(|| {
            jgenesis_debugger_frontend::partial_clone_debug_fn(
                jgenesis_debugger_frontend::gba::render_fn(),
            )
        })
    }
}

fn new_solar_state(config: &GameBoyAdvanceConfig) -> SolarSensorState {
    SolarSensorState {
        brightness: config.solar_min_brightness,
        brightness_step: config.solar_brightness_step,
        min_brightness: config.solar_min_brightness,
        max_brightness: config.solar_max_brightness,
    }
}
