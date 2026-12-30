use crate::config::{CommonConfig, GameBoyConfig};
use crate::mainloop::create::{CreatableEmulator, ReadInputResult, convert_genesis_mappings};
use crate::mainloop::{CreatedEmulator, NativeDebugFn, create, file_name_no_ext};
use crate::{NativeEmulator, NativeEmulatorError, NativeEmulatorResult, extensions};
use gb_config::GameBoyButton;
use gb_core::api::{BootRoms, GameBoyEmulator};
use genesis_config::GenesisButton;
use jgenesis_common::frontend::SaveWriter;
use jgenesis_common::input::Player;
use jgenesis_native_config::input::gamepad::GamepadProfile;
use jgenesis_native_config::input::mappings::ButtonMappingVec;
use std::fs;
use std::path::PathBuf;

pub type NativeGameBoyEmulator = NativeEmulator<GameBoyEmulator>;

impl CreatableEmulator for GameBoyEmulator {
    type NativeConfig = GameBoyConfig;
    type CreateInput = Vec<u8>;

    fn read_create_input(
        config: &Self::NativeConfig,
    ) -> NativeEmulatorResult<ReadInputResult<Self::CreateInput>> {
        create::read_rom_file(
            &config.common.rom_file_path,
            &extensions::GB_GBC,
            config.common.apply_patches,
        )
    }

    fn create(
        input: ReadInputResult<Self::CreateInput>,
        config: &Self::NativeConfig,
        save_writer: &mut impl SaveWriter,
    ) -> NativeEmulatorResult<CreatedEmulator<Self>> {
        let dmg_boot_rom = load_boot_rom(
            config.dmg_boot_rom,
            config.dmg_boot_rom_path.as_ref(),
            NativeEmulatorError::GbNoDmgBootRom,
        )?;
        let cgb_boot_rom = load_boot_rom(
            config.cgb_boot_rom,
            config.cgb_boot_rom_path.as_ref(),
            NativeEmulatorError::GbNoCgbBootRom,
        )?;
        let boot_roms = BootRoms { dmg: dmg_boot_rom, cgb: cgb_boot_rom };

        let emulator =
            GameBoyEmulator::create(input.input, boot_roms, config.emulator_config, save_writer)?;

        let rom_title = file_name_no_ext(&input.rom_path)?;
        let window_title = format!("gb - {rom_title}");

        Ok(CreatedEmulator { emulator, window_title })
    }

    fn common_config(config: &Self::NativeConfig) -> &CommonConfig {
        &config.common
    }

    fn emulator_config(config: &Self::NativeConfig) -> &Self::Config {
        &config.emulator_config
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
                GenesisButton::Up => GameBoyButton::Up,
                GenesisButton::Left => GameBoyButton::Left,
                GenesisButton::Right => GameBoyButton::Right,
                GenesisButton::Down => GameBoyButton::Down,
                GenesisButton::B => GameBoyButton::B,
                GenesisButton::C => GameBoyButton::A,
                GenesisButton::Start => GameBoyButton::Start,
                GenesisButton::Mode => GameBoyButton::Select,
                _ => return None,
            })
        })
    }

    fn debug_fn() -> Option<NativeDebugFn<Self>> {
        Some(|| {
            jgenesis_debugger_frontend::partial_clone_debug_fn(
                jgenesis_debugger_frontend::gb::render_fn(),
            )
        })
    }
}

fn load_boot_rom(
    load: bool,
    path: Option<&PathBuf>,
    no_boot_rom_err: NativeEmulatorError,
) -> NativeEmulatorResult<Option<Vec<u8>>> {
    if !load {
        return Ok(None);
    }

    let Some(path) = path else { return Err(no_boot_rom_err) };

    let boot_rom = fs::read(path).map_err(NativeEmulatorError::GbBootRomLoad)?;
    Ok(Some(boot_rom))
}
