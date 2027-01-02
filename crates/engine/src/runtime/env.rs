use ironside_core::a11y::AccessibilityPreferences;
use ironside_core::viewport::{InputModality, ViewportEnvironment};

use super::{Runtime, RuntimeDirtyFlags};

impl Runtime {
    /// Updates the read-only responsive viewport environment (`ViewportClass` + `InputModality`).
    pub fn set_viewport_environment(&mut self, env: ViewportEnvironment) {
        if self.viewport_env != env {
            self.viewport_env = env;
            self.mark_dirty(RuntimeDirtyFlags::WIDGET_TREE);
        }
    }

    /// Updates only the primary [`InputModality`] while preserving size.
    pub fn set_input_modality(&mut self, modality: InputModality) {
        let mut env = self.viewport_env;
        env.input_modality = modality;
        self.set_viewport_environment(env);
    }

    pub const fn viewport_environment(&self) -> ViewportEnvironment {
        self.viewport_env
    }

    /// Updates six-platform accessibility preferences (`font_scale`, `high_contrast`,
    /// `forced_colors`, `reduced_motion`, `reduced_transparency`, `screen_reader_active`).
    pub fn set_accessibility_preferences(&mut self, prefs: AccessibilityPreferences) {
        let prev = self.accessibility_prefs;
        self.accessibility_prefs = prefs;
        self.set_reduced_motion(prefs.reduced_motion);
        if (prev.clamped_font_scale() - prefs.clamped_font_scale()).abs() > 1e-4 {
            self.mark_dirty(RuntimeDirtyFlags::WIDGET_TREE);
        }
        if prev.reduced_transparency != prefs.reduced_transparency
            || prev.high_contrast != prefs.high_contrast
            || prev.forced_colors != prefs.forced_colors
        {
            self.mark_dirty(RuntimeDirtyFlags::WIDGET_TREE);
        }
    }

    pub const fn accessibility_preferences(&self) -> AccessibilityPreferences {
        self.accessibility_prefs
    }
}
