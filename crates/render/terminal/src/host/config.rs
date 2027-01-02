//! Configuration types for interactive terminal hosting (viewport mode, exit policy, and
//! modern terminal protocol toggles).

/// Viewport presentation mode for [`super::TerminalHost`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TerminalViewportMode {
    /// Full-screen alternate screen buffer (restores prior shell screen on exit).
    #[default]
    AlternateScreen,
    /// Inline viewport anchored below the current shell cursor, preserving terminal scrollback.
    Inline { height: u16 },
}

/// Exit shortcut policy for [`super::TerminalHost`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TerminalExitPolicy {
    /// Only `Ctrl+C` exits; `Escape` is always delivered to the component tree.
    CtrlCOnly,
    /// `Ctrl+C` always exits; `Escape` exits only when neither an overlay nor any widget consumed it.
    #[default]
    CtrlCOrUnhandledEsc,
    /// Legacy immediate exit on either `Ctrl+C` or `Escape` before dispatching to the tree.
    CtrlCOrEsc,
}

/// Result of dispatching a single [`super::TerminalInput`] into [`super::TerminalApp`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InputOutcome {
    /// `true` when an overlay dismissed, focus cycled, or a widget explicitly stopped propagation.
    pub handled: bool,
    /// `true` when the cell buffer was re-rendered after processing the input.
    pub rendered: bool,
}

/// Runtime options for [`super::TerminalHost`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalHostConfig {
    pub viewport: TerminalViewportMode,
    pub exit_policy: TerminalExitPolicy,
    /// Wraps each differential flush in DEC Mode 2026 synchronized output (`BSU`/`ESU`).
    pub synchronized_output: bool,
    /// Negotiates Kitty keyboard protocol enhancement flags when supported by the host terminal.
    pub kitty_keyboard: bool,
    pub mouse_capture: bool,
    pub bracketed_paste: bool,
    /// Positions the native terminal cursor at the focused input's caret when present.
    pub hardware_cursor: bool,
}

impl Default for TerminalHostConfig {
    fn default() -> Self {
        Self {
            viewport: TerminalViewportMode::AlternateScreen,
            exit_policy: TerminalExitPolicy::CtrlCOrUnhandledEsc,
            synchronized_output: true,
            kitty_keyboard: true,
            mouse_capture: true,
            bracketed_paste: true,
            hardware_cursor: true,
        }
    }
}

impl TerminalHostConfig {
    pub fn inline(height: u16) -> Self {
        Self {
            viewport: TerminalViewportMode::Inline {
                height: height.max(1),
            },
            ..Self::default()
        }
    }

    pub const fn with_viewport(mut self, viewport: TerminalViewportMode) -> Self {
        self.viewport = viewport;
        self
    }

    pub const fn with_exit_policy(mut self, exit_policy: TerminalExitPolicy) -> Self {
        self.exit_policy = exit_policy;
        self
    }

    pub const fn with_synchronized_output(mut self, enabled: bool) -> Self {
        self.synchronized_output = enabled;
        self
    }

    pub const fn with_kitty_keyboard(mut self, enabled: bool) -> Self {
        self.kitty_keyboard = enabled;
        self
    }

    pub const fn with_mouse_capture(mut self, enabled: bool) -> Self {
        self.mouse_capture = enabled;
        self
    }

    pub const fn with_hardware_cursor(mut self, enabled: bool) -> Self {
        self.hardware_cursor = enabled;
        self
    }
}
