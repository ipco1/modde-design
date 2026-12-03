//! The `composition_create` the app sends for a frame the user animates (the browser's "Animate", Ctrl+N, "New
//! composition"): the length and frame rate come from Settings › Motion › New compositions (MO27.2), not from the
//! constants an agent's `composition_create` without them falls back to.

use fc_core::Id;
use fc_core::design_tree::NodeRef;
use fc_core::motion::apply::CompositionCreate;

/// A `composition_create` of `frame`, named `name` (the frame's name when `None`), `duration_ms` long at `fps`.
pub fn create_op(frame: Id, name: Option<String>, (duration_ms, fps): (f32, f32)) -> CompositionCreate {
    CompositionCreate {
        frame: NodeRef::Id(frame),
        name,
        id: None,
        duration_ms: Some(duration_ms),
        fps: Some(fps),
        background: None,
        repeat: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::Prefs;

    #[test]
    fn the_length_and_fps_are_the_ones_given() {
        let create = create_op(7, Some("Intro".to_owned()), (3_000.0, 30.0));
        assert_eq!(create.duration_ms, Some(3_000.0));
        assert_eq!(create.fps, Some(30.0));
        assert_eq!(create.name.as_deref(), Some("Intro"));
    }

    #[test]
    fn the_preferences_start_at_figma_motions_two_seconds_and_rives_sixty_fps() {
        let prefs = Prefs::default();
        assert_eq!((prefs.default_composition_duration_ms, prefs.default_composition_fps), (2_000.0, 60.0));
    }

    #[test]
    fn the_defaults_can_be_changed_and_out_of_range_values_are_refused() {
        use fc_core::remote::PrefsSet;
        let mut prefs = Prefs::default();
        let set = PrefsSet {
            default_composition_duration_ms: Some(5_000.0),
            default_composition_fps: Some(24.0),
            ..Default::default()
        };
        crate::prefs::check(&set).expect("a valid default");
        crate::prefs::patch(&mut prefs, &set);
        assert_eq!((prefs.default_composition_duration_ms, prefs.default_composition_fps), (5_000.0, 24.0));
        let bad = [
            PrefsSet { default_composition_duration_ms: Some(0.0), ..Default::default() },
            PrefsSet { default_composition_duration_ms: Some(99.0), ..Default::default() },
            PrefsSet { default_composition_duration_ms: Some(3_600_001.0), ..Default::default() },
            PrefsSet { default_composition_duration_ms: Some(f32::NAN), ..Default::default() },
            PrefsSet { default_composition_fps: Some(0.5), ..Default::default() },
            PrefsSet { default_composition_fps: Some(241.0), ..Default::default() },
            PrefsSet { default_composition_fps: Some(f32::INFINITY), ..Default::default() },
        ];
        for set in bad {
            assert!(crate::prefs::check(&set).is_err(), "{set:?} was accepted");
        }
    }

    #[test]
    fn the_time_units_default_to_the_time_code_and_can_be_picked() {
        use fc_core::motion::time_entry::TimeUnits;
        use fc_core::remote::PrefsSet;
        let mut prefs = Prefs::default();
        assert_eq!(prefs.time_units, TimeUnits::Timecode);
        crate::prefs::patch(&mut prefs, &PrefsSet { time_units: Some(TimeUnits::Frames), ..Default::default() });
        assert_eq!(prefs.time_units, TimeUnits::Frames);
        let json = serde_json::to_string(&prefs).unwrap();
        assert!(json.contains("\"time_units\":\"frames\""), "{json}");
    }
}
