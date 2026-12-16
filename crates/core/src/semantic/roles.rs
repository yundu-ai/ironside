use serde::{Deserialize, Serialize};

/// Eight standard semantic node families aligned with WAI-ARIA 1.2/1.3 and WHATWG HTML elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SemanticFamily {
    DocumentAndLandmarks,
    TextAndInline,
    StructuredData,
    FormsAndControls,
    OverlayAndLiveRegions,
    RichMedia,
    Graphics,
    HostAndCustom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SemanticRole {
    Document,
    Region,
    Section,
    Header,
    Footer,
    Nav,
    Main,
    Aside,
    Heading,
    Paragraph,
    Article,
    Figure,
    Figcaption,
    Separator,

    Text,
    Link,
    Code,
    Pre,
    Quote,
    Emphasis,
    Strong,
    Time,
    Badge,

    List,
    ListItem,
    DescriptionList,
    Table,
    Row,
    Cell,
    ColumnHeader,
    RowHeader,
    Tree,
    TreeItem,
    Grid,

    Form,
    Button,
    TextInput,
    TextArea,
    Checkbox,
    Radio,
    Switch,
    Select,
    Combobox,
    Option,
    Slider,
    SpinButton,
    DateTime,
    Color,
    FilePicker,
    Progress,
    Meter,

    Dialog,
    AlertDialog,
    Popover,
    Tooltip,
    Menu,
    MenuItem,
    TabList,
    Tab,
    TabPanel,
    Disclosure,
    Status,
    Alert,

    Image,
    Audio,
    Video,
    MediaTrack,

    VectorGraphic,
    Canvas,

    NativeIsland,
    Custom,
}

impl SemanticRole {
    pub const fn family(self) -> SemanticFamily {
        match self {
            Self::Document
            | Self::Region
            | Self::Section
            | Self::Header
            | Self::Footer
            | Self::Nav
            | Self::Main
            | Self::Aside
            | Self::Heading
            | Self::Paragraph
            | Self::Article
            | Self::Figure
            | Self::Figcaption
            | Self::Separator => SemanticFamily::DocumentAndLandmarks,

            Self::Text
            | Self::Link
            | Self::Code
            | Self::Pre
            | Self::Quote
            | Self::Emphasis
            | Self::Strong
            | Self::Time
            | Self::Badge => SemanticFamily::TextAndInline,

            Self::List
            | Self::ListItem
            | Self::DescriptionList
            | Self::Table
            | Self::Row
            | Self::Cell
            | Self::ColumnHeader
            | Self::RowHeader
            | Self::Tree
            | Self::TreeItem
            | Self::Grid => SemanticFamily::StructuredData,

            Self::Form
            | Self::Button
            | Self::TextInput
            | Self::TextArea
            | Self::Checkbox
            | Self::Radio
            | Self::Switch
            | Self::Select
            | Self::Combobox
            | Self::Option
            | Self::Slider
            | Self::SpinButton
            | Self::DateTime
            | Self::Color
            | Self::FilePicker
            | Self::Progress
            | Self::Meter => SemanticFamily::FormsAndControls,

            Self::Dialog
            | Self::AlertDialog
            | Self::Popover
            | Self::Tooltip
            | Self::Menu
            | Self::MenuItem
            | Self::TabList
            | Self::Tab
            | Self::TabPanel
            | Self::Disclosure
            | Self::Status
            | Self::Alert => SemanticFamily::OverlayAndLiveRegions,

            Self::Image | Self::Audio | Self::Video | Self::MediaTrack => SemanticFamily::RichMedia,

            Self::VectorGraphic | Self::Canvas => SemanticFamily::Graphics,

            Self::NativeIsland | Self::Custom => SemanticFamily::HostAndCustom,
        }
    }

    /// Returns `true` for landmark and root-container roles that auto-expand in summary views.
    pub const fn is_landmark(self) -> bool {
        matches!(
            self,
            Self::Document
                | Self::Region
                | Self::Section
                | Self::Header
                | Self::Footer
                | Self::Nav
                | Self::Main
                | Self::Aside
                | Self::Form
                | Self::Dialog
                | Self::AlertDialog
        )
    }

    /// Returns `true` for collection roles that collapse with pagination in summary views.
    pub const fn is_collection(self) -> bool {
        matches!(
            self,
            Self::List | Self::DescriptionList | Self::Table | Self::Tree | Self::Grid
        )
    }
}

/// WAI-ARIA live-region announcement politeness level.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum LiveRegionPoliteness {
    #[default]
    Off,
    Polite,
    Assertive,
}
