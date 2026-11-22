//! Tools for audio cards (DR5.9).

use super::{Tool, kind_tool};
use fc_core::kinds::audio::AudioUpdate;
use fc_core::kinds::AudioCommand;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("audio_update", Audio, AudioCommand::Update, AudioUpdate),
    ]
}

/// MCP tool name of a audio command.
pub(super) fn tool_name(cmd: &AudioCommand) -> &'static str {
    match cmd {
        AudioCommand::Update(_) => "audio_update",
    }
}
