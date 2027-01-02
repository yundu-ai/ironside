//! Declarative desktop menu bar and system tray specifications with optional native builders.

/// Single entry inside an [`AppMenuSpec`] or nested submenu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuEntrySpec {
    Item {
        id: String,
        label: String,
        enabled: bool,
    },
    Separator,
    Submenu {
        title: String,
        items: Vec<MenuEntrySpec>,
    },
}

impl MenuEntrySpec {
    /// Creates an enabled menu item entry.
    pub fn item(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self::Item {
            id: id.into(),
            label: label.into(),
            enabled: true,
        }
    }

    /// Creates a disabled menu item entry.
    pub fn disabled_item(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self::Item {
            id: id.into(),
            label: label.into(),
            enabled: false,
        }
    }

    /// Creates a visual separator entry.
    pub const fn separator() -> Self {
        Self::Separator
    }

    /// Creates a nested submenu entry.
    pub fn submenu(title: impl Into<String>, items: Vec<MenuEntrySpec>) -> Self {
        Self::Submenu {
            title: title.into(),
            items,
        }
    }
}

/// High-level declarative application or context menu tree specification.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppMenuSpec {
    pub entries: Vec<MenuEntrySpec>,
}

impl AppMenuSpec {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_entries(entries: Vec<MenuEntrySpec>) -> Self {
        Self { entries }
    }

    pub fn entry(mut self, entry: MenuEntrySpec) -> Self {
        self.entries.push(entry);
        self
    }

    pub fn item(mut self, id: impl Into<String>, label: impl Into<String>, enabled: bool) -> Self {
        self.entries.push(MenuEntrySpec::Item {
            id: id.into(),
            label: label.into(),
            enabled,
        });
        self
    }

    pub fn separator(mut self) -> Self {
        self.entries.push(MenuEntrySpec::Separator);
        self
    }

    pub fn submenu(mut self, title: impl Into<String>, items: Vec<MenuEntrySpec>) -> Self {
        self.entries.push(MenuEntrySpec::Submenu {
            title: title.into(),
            items,
        });
        self
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Recursively collects all menu item IDs in depth-first traversal order.
    pub fn item_ids(&self) -> Vec<&str> {
        fn collect<'a>(entries: &'a [MenuEntrySpec], out: &mut Vec<&'a str>) {
            for entry in entries {
                match entry {
                    MenuEntrySpec::Item { id, .. } => out.push(id.as_str()),
                    MenuEntrySpec::Separator => {}
                    MenuEntrySpec::Submenu { items, .. } => collect(items, out),
                }
            }
        }
        let mut ids = Vec::new();
        collect(&self.entries, &mut ids);
        ids
    }
}

/// High-level declarative system tray configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrayConfig {
    pub tooltip: String,
    pub menu: Option<AppMenuSpec>,
}

impl TrayConfig {
    pub fn new(tooltip: impl Into<String>) -> Self {
        Self {
            tooltip: tooltip.into(),
            menu: None,
        }
    }

    pub fn with_menu(mut self, menu: AppMenuSpec) -> Self {
        self.menu = Some(menu);
        self
    }
}

#[cfg(all(
    any(feature = "desktop-menus", feature = "desktop-tray"),
    any(target_os = "macos", target_os = "windows")
))]
macro_rules! define_menu_builder {
    ($fn_name:ident, $sub_fn_name:ident, $($menu_mod:ident)::+) => {
        fn $sub_fn_name(
            submenu: &$($menu_mod)::+::Submenu,
            entries: &[MenuEntrySpec],
        ) -> Result<(), String> {
            for entry in entries {
                match entry {
                    MenuEntrySpec::Item { id, label, enabled } => {
                        let item = $($menu_mod)::+::MenuItem::with_id(
                            id.as_str(),
                            label.as_str(),
                            *enabled,
                            None,
                        );
                        submenu.append(&item).map_err(|err| err.to_string())?;
                    }
                    MenuEntrySpec::Separator => {
                        let sep = $($menu_mod)::+::PredefinedMenuItem::separator();
                        submenu.append(&sep).map_err(|err| err.to_string())?;
                    }
                    MenuEntrySpec::Submenu { title, items } => {
                        let child = $($menu_mod)::+::Submenu::new(title.as_str(), true);
                        $sub_fn_name(&child, items)?;
                        submenu.append(&child).map_err(|err| err.to_string())?;
                    }
                }
            }
            Ok(())
        }

        fn $fn_name(spec: &AppMenuSpec) -> Result<$($menu_mod)::+::Menu, String> {
            #[cfg(target_os = "macos")]
            if objc2::MainThreadMarker::new().is_none() {
                return Err("native macOS menus must be created on the main thread".to_string());
            }
            let menu = $($menu_mod)::+::Menu::new();
            for entry in &spec.entries {
                match entry {
                    MenuEntrySpec::Item { id, label, enabled } => {
                        let item = $($menu_mod)::+::MenuItem::with_id(
                            id.as_str(),
                            label.as_str(),
                            *enabled,
                            None,
                        );
                        menu.append(&item).map_err(|err| err.to_string())?;
                    }
                    MenuEntrySpec::Separator => {
                        let sep = $($menu_mod)::+::PredefinedMenuItem::separator();
                        menu.append(&sep).map_err(|err| err.to_string())?;
                    }
                    MenuEntrySpec::Submenu { title, items } => {
                        let child = $($menu_mod)::+::Submenu::new(title.as_str(), true);
                        $sub_fn_name(&child, items)?;
                        menu.append(&child).map_err(|err| err.to_string())?;
                    }
                }
            }
            Ok(menu)
        }
    };
}

#[cfg(all(
    feature = "desktop-menus",
    any(target_os = "macos", target_os = "windows")
))]
define_menu_builder!(build_muda_menu_inner, append_muda_submenu, muda);

/// Builds a native [`muda::Menu`] from a declarative [`AppMenuSpec`].
#[cfg(all(
    feature = "desktop-menus",
    any(target_os = "macos", target_os = "windows")
))]
pub fn build_muda_menu(spec: &AppMenuSpec) -> Result<muda::Menu, String> {
    build_muda_menu_inner(spec)
}

#[cfg(all(
    feature = "desktop-tray",
    any(target_os = "macos", target_os = "windows")
))]
define_menu_builder!(build_tray_menu_inner, append_tray_submenu, tray_icon::menu);

/// Builds a pre-configured [`tray_icon::TrayIconBuilder`] from a declarative [`TrayConfig`].
///
/// Callers can attach an icon (`.with_icon(...)`) or further customize the builder before calling
/// `.build()`.
#[cfg(all(
    feature = "desktop-tray",
    any(target_os = "macos", target_os = "windows")
))]
pub fn build_tray_icon_builder(config: &TrayConfig) -> Result<tray_icon::TrayIconBuilder, String> {
    let mut builder = tray_icon::TrayIconBuilder::new();
    if !config.tooltip.is_empty() {
        builder = builder.with_tooltip(&config.tooltip);
    }
    if let Some(menu_spec) = &config.menu {
        let menu = build_tray_menu_inner(menu_spec)?;
        builder = builder.with_menu(Box::new(menu));
    }
    Ok(builder)
}

/// Builds a live [`tray_icon::TrayIcon`] from a declarative [`TrayConfig`] and RGBA icon pixels.
#[cfg(all(
    feature = "desktop-tray",
    any(target_os = "macos", target_os = "windows")
))]
pub fn build_tray_icon(
    config: &TrayConfig,
    rgba: Vec<u8>,
    width: u32,
    height: u32,
) -> Result<tray_icon::TrayIcon, String> {
    let icon = tray_icon::Icon::from_rgba(rgba, width, height).map_err(|err| err.to_string())?;
    build_tray_icon_builder(config)?
        .with_icon(icon)
        .build()
        .map_err(|err| err.to_string())
}

/// Flattened DBusMenu (`com.canonical.dbusmenu`) entry node derived from [`AppMenuSpec`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinuxMenuItem {
    pub numeric_id: i32,
    pub parent_id: i32,
    pub command_id: Option<String>,
    pub label: String,
    pub enabled: bool,
    pub is_separator: bool,
}

/// Pure-Rust Linux DBusMenu model usable with StatusNotifierItem without GTK C dependencies.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinuxMenuModel {
    pub items: Vec<LinuxMenuItem>,
}

impl LinuxMenuModel {
    /// Builds a deterministic DBusMenu node table from an [`AppMenuSpec`].
    pub fn from_spec(spec: &AppMenuSpec) -> Self {
        fn push_entries(
            entries: &[MenuEntrySpec],
            parent_id: i32,
            next_id: &mut i32,
            out: &mut Vec<LinuxMenuItem>,
        ) {
            for entry in entries {
                let numeric_id = *next_id;
                *next_id += 1;
                match entry {
                    MenuEntrySpec::Item { id, label, enabled } => out.push(LinuxMenuItem {
                        numeric_id,
                        parent_id,
                        command_id: Some(id.clone()),
                        label: label.clone(),
                        enabled: *enabled,
                        is_separator: false,
                    }),
                    MenuEntrySpec::Separator => out.push(LinuxMenuItem {
                        numeric_id,
                        parent_id,
                        command_id: None,
                        label: String::new(),
                        enabled: true,
                        is_separator: true,
                    }),
                    MenuEntrySpec::Submenu { title, items } => {
                        out.push(LinuxMenuItem {
                            numeric_id,
                            parent_id,
                            command_id: None,
                            label: title.clone(),
                            enabled: true,
                            is_separator: false,
                        });
                        push_entries(items, numeric_id, next_id, out);
                    }
                }
            }
        }

        let mut items = Vec::new();
        let mut next_id = 1;
        push_entries(&spec.entries, 0, &mut next_id, &mut items);
        Self { items }
    }

    /// Resolves a DBusMenu integer item id back to its application command id string.
    pub fn command_id_for(&self, numeric_id: i32) -> Option<&str> {
        self.items
            .iter()
            .find(|item| item.numeric_id == numeric_id && item.enabled)
            .and_then(|item| item.command_id.as_deref())
    }
}

/// Pure-Rust Linux StatusNotifierItem (`org.kde.StatusNotifierItem`) tray handle.
///
/// When registered via [`register_linux_status_notifier_item`] on Linux, this handle retains the
/// underlying D-Bus session connection so the watcher registration remains live until the
/// `LinuxTrayItem` (and all clones sharing its keep-alive handle) is dropped.
#[derive(Debug, Clone)]
pub struct LinuxTrayItem {
    pub service_name: String,
    pub object_path: String,
    pub tooltip: String,
    pub menu: LinuxMenuModel,
    pub registered_with_watcher: bool,
    #[cfg(target_os = "linux")]
    session_keepalive: Option<std::sync::Arc<std::sync::Mutex<super::dbus::SessionDbusConnection>>>,
}

impl PartialEq for LinuxTrayItem {
    fn eq(&self, other: &Self) -> bool {
        self.service_name == other.service_name
            && self.object_path == other.object_path
            && self.tooltip == other.tooltip
            && self.menu == other.menu
            && self.registered_with_watcher == other.registered_with_watcher
    }
}

impl Eq for LinuxTrayItem {}

impl LinuxTrayItem {
    /// Constructs a StatusNotifierItem descriptor and DBusMenu tree from [`TrayConfig`].
    pub fn from_config(service_name: impl Into<String>, config: &TrayConfig) -> Self {
        let menu = config
            .menu
            .as_ref()
            .map(LinuxMenuModel::from_spec)
            .unwrap_or_default();
        Self {
            service_name: service_name.into(),
            object_path: "/StatusNotifierItem".to_string(),
            tooltip: config.tooltip.clone(),
            menu,
            registered_with_watcher: false,
            #[cfg(target_os = "linux")]
            session_keepalive: None,
        }
    }

    /// Returns `true` while this tray item retains an active Linux D-Bus session registration.
    pub fn is_session_alive(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            self.registered_with_watcher && self.session_keepalive.is_some()
        }
        #[cfg(not(target_os = "linux"))]
        {
            false
        }
    }
}

/// Registers a StatusNotifierItem service with the Linux session D-Bus
/// `org.kde.StatusNotifierWatcher` daemon without GTK or `libappindicator` C bindings.
///
/// The returned [`LinuxTrayItem`] keeps the session D-Bus connection open for the lifetime of the
/// handle so `StatusNotifierWatcher` does not immediately unregister the item on disconnect.
/// Returns a structured error on non-Linux hosts or headless Linux environments lacking a
/// running StatusNotifierWatcher.
pub fn register_linux_status_notifier_item(
    service_name: impl Into<String>,
    config: &TrayConfig,
) -> Result<LinuxTrayItem, String> {
    let mut item = LinuxTrayItem::from_config(service_name, config);

    #[cfg(target_os = "linux")]
    {
        use std::sync::{Arc, Mutex};

        use super::dbus::{DbusBodyEncoder, SessionDbusConnection};

        let mut enc = DbusBodyEncoder::new();
        enc.push_string(&item.service_name);
        let body = enc.into_bytes();

        let mut conn = SessionDbusConnection::connect()?;
        conn.call(
            "org.kde.StatusNotifierWatcher",
            "/StatusNotifierWatcher",
            "org.kde.StatusNotifierWatcher",
            "RegisterStatusNotifierItem",
            "s",
            &body,
        )?;
        item.session_keepalive = Some(Arc::new(Mutex::new(conn)));
        item.registered_with_watcher = true;
        Ok(item)
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = &mut item;
        Err("Linux StatusNotifierItem registration is only supported on Linux desktops".to_string())
    }
}
