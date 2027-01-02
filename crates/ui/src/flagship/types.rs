//! Core value types for the Daypulse flagship application (`HobbyCategory`, `DaypulseTab`,
//! and `SessionEntry`).

use ironside_core::style::Color;

/// High-saturation editorial category palette inspired by tactile iOS journal cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HobbyCategory {
    Reading,
    Movies,
    Music,
    Photos,
    Gaming,
}

impl HobbyCategory {
    pub const ALL: [Self; 5] = [
        Self::Movies,
        Self::Reading,
        Self::Music,
        Self::Photos,
        Self::Gaming,
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Reading => "reading",
            Self::Movies => "movies",
            Self::Music => "music",
            Self::Photos => "photos",
            Self::Gaming => "gaming",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Reading => "Reading",
            Self::Movies => "Movies",
            Self::Music => "Music",
            Self::Photos => "Photos",
            Self::Gaming => "Gaming",
        }
    }

    pub const fn volume_label(self) -> &'static str {
        match self {
            Self::Movies => "VOL. 01",
            Self::Reading => "VOL. 02",
            Self::Music => "VOL. 03",
            Self::Photos => "VOL. 04",
            Self::Gaming => "VOL. 05",
        }
    }

    pub const fn accent_color(self) -> Color {
        match self {
            Self::Reading => Color::rgb(248, 214, 99), // Warm butter yellow #F8D663
            Self::Movies => Color::rgb(59, 91, 219),   // Cobalt royal blue #3B5BDB
            Self::Music => Color::rgb(247, 187, 211),  // Soft pastel pink #F7BBD3
            Self::Photos => Color::rgb(46, 111, 109),  // Deep teal emerald #2E6F6D
            Self::Gaming => Color::rgb(91, 75, 231),   // Indigo violet #5B4BE7
        }
    }

    pub const fn text_on_accent(self) -> Color {
        match self {
            Self::Reading | Self::Music => Color::rgb(17, 17, 17),
            Self::Movies | Self::Photos | Self::Gaming => Color::rgb(255, 255, 255),
        }
    }

    pub fn from_slug(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "reading" => Some(Self::Reading),
            "movies" => Some(Self::Movies),
            "music" => Some(Self::Music),
            "photos" => Some(Self::Photos),
            "gaming" => Some(Self::Gaming),
            _ => None,
        }
    }
}

/// Primary navigation tabs matching the floating bottom bar & desktop rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DaypulseTab {
    #[default]
    Today,
    MyShelf,
    WeeklyRecap,
    History,
}

impl DaypulseTab {
    pub fn from_slug(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "today" => Some(Self::Today),
            "shelf" | "my_shelf" | "myshelf" => Some(Self::MyShelf),
            "recap" | "weekly_recap" => Some(Self::WeeklyRecap),
            "history" | "search" => Some(Self::History),
            _ => None,
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Today => "today",
            Self::MyShelf => "my_shelf",
            Self::WeeklyRecap => "weekly_recap",
            Self::History => "history",
        }
    }
}

/// Single logged hobby/focus session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionEntry {
    pub id: u64,
    pub category: HobbyCategory,
    pub title: String,
    pub notes: String,
    pub duration_min: u32,
    /// Day of week index `0..=6` (`Mon`..=`Sun`).
    pub day_index: usize,
}
