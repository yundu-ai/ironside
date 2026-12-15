use serde::{Deserialize, Serialize};

/// 8 大标准语义节点族（对标 WAI-ARIA 1.2/1.3 与 WHATWG HTML Elements 语义分类）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SemanticFamily {
    /// 族 1：文档与地标。
    DocumentAndLandmarks,
    /// 族 2：文本与内联语义。
    TextAndInline,
    /// 族 3：结构化数据（列表、表格、树与网格）。
    StructuredData,
    /// 族 4：表单与交互控件。
    FormsAndControls,
    /// 族 5：浮层、导航与实时通知。
    OverlayAndLiveRegions,
    /// 族 6：音视频与媒体轨道。
    RichMedia,
    /// 族 7：矢量图形与画布。
    Graphics,
    /// 族 8：宿主边界与自定义扩展。
    HostAndCustom,
}

/// 统一语义树角色枚举（覆盖全部 8 大标准语义族）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SemanticRole {
    // 1. 文档与地标（Document & Landmarks）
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

    // 2. 文本与内联语义（Text & Rich Inline）
    Text,
    Link,
    Code,
    Pre,
    Quote,
    Emphasis,
    Strong,
    Time,
    Badge,

    // 3. 结构化数据（Structured Data）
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

    // 4. 表单与交互控件（Interactive & Form Controls）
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

    // 5. 浮层、导航与实时通知（Overlay & Live Regions）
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

    // 6. 音视频与媒体轨道（Rich Media）
    Image,
    Audio,
    Video,
    MediaTrack,

    // 7. 矢量图形与画布（Graphics）
    VectorGraphic,
    Canvas,

    // 8. 宿主边界与自定义扩展（Host & Custom）
    NativeIsland,
    Custom,
}

impl SemanticRole {
    /// 返回当前角色所属的 8 大标准语义族之一。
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

    /// 是否属于地标或根容器角色（用于摘要视图自动展开）。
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

    /// 是否属于长集合容器（用于摘要视图折叠计数与分页）。
    pub const fn is_collection(self) -> bool {
        matches!(
            self,
            Self::List | Self::DescriptionList | Self::Table | Self::Tree | Self::Grid
        )
    }
}

/// WAI-ARIA Live Region 通知优先级。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum LiveRegionPoliteness {
    #[default]
    Off,
    Polite,
    Assertive,
}
