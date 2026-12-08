//! Host embedding profile for running `PhotocraftApp` seamlessly inside a parent desktop studio
//! (such as RAW 47 — by Veylo) while keeping standalone PhotoCraft byte-for-byte identical when
//! using [`HostProfile::standalone`].

use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;

use craft::behavior::dock::Action;
use craft::theme::{AppSizes, ModeChoice, ThemeDef, resolve_sized};
use craft::ui::rails::ToolTips;

use crate::PhotocraftApp;
use crate::state::Tool;

/// Host-supplied theme definition and optional size overrides pinned onto PhotoCraft's UI.
#[derive(Clone, Debug)]
pub struct HostTheme {
    pub def: Arc<ThemeDef>,
    pub dark: bool,
    pub sizes: Option<Arc<AppSizes>>,
}

/// Configuration controlling how `PhotocraftApp` behaves when embedded inside a host application.
#[derive(Clone)]
pub struct HostProfile {
    /// Use `AppShell::embedded`, skip OS window title/fullscreen/close-intercept & PhotoCraft updater.
    pub embedded: bool,
    /// Customer-facing application name for framework `AppInfo` and alert dialog titles.
    pub app_name: &'static str,
    /// Never show the standalone Welcome/Home screen or open files on empty-canvas double-click.
    pub disable_home_screen: bool,
    /// Hide the standalone Home button at the start of the Options bar.
    pub hide_home_button: bool,
    /// Hide the standalone Share / Search / Workspace Switcher cluster at the end of the Options bar.
    pub hide_options_trailing: bool,
    /// Hide the document tab strip (`[name @ zoom% ×]`) when the host manages active documents.
    pub hide_document_tabs: bool,
    /// Hide the `"Add or generate images"` footer button on the left tool rail.
    pub hide_add_image_button: bool,
    /// When `Some`, pins the host's `ThemeDef` and dark/light state instead of PhotoCraft's theme suite.
    pub theme_override: Option<HostTheme>,
    /// Let the host own display scaling and `egui::ThemePreference` (skip PhotoCraft's `set_zoom_factor`
    /// and `ThemePreference::System` resets).
    pub own_display_scale: bool,
    /// Exact command IDs excluded from menus, shortcuts, tool cycling, and `menus::invoke`.
    pub blocked_commands: HashSet<String>,
    /// Command ID prefixes excluded from menus, shortcuts, tool cycling, and `menus::invoke`.
    pub blocked_prefixes: Vec<String>,
    /// Explicit allowlist overriding [`Self::blocked_prefixes`] (e.g. `"file.placeEmbedded"`).
    pub allowed_commands: HashSet<String>,
    /// Panel IDs excluded from the `Window` menu and refused by `panel_docking::show_panel`.
    pub hidden_panels: HashSet<String>,
    /// Optional host-supplied rich hover preview cards for toolbar buttons and flyout rows.
    pub tool_tips: Option<Arc<dyn ToolTips<Tool> + Send + Sync>>,
    /// Monotonic revision bumped whenever host settings change so cached menus and keymaps refresh.
    pub revision: u64,
}

impl fmt::Debug for HostProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostProfile")
            .field("embedded", &self.embedded)
            .field("app_name", &self.app_name)
            .field("revision", &self.revision)
            .field("has_tool_tips", &self.tool_tips.is_some())
            .finish_non_exhaustive()
    }
}

impl Default for HostProfile {
    fn default() -> Self {
        Self::standalone()
    }
}

impl HostProfile {
    /// Default standalone PhotoCraft behaviour (zero embedded restrictions).
    pub fn standalone() -> Self {
        Self {
            embedded: false,
            app_name: "PhotoCraft",
            disable_home_screen: false,
            hide_home_button: false,
            hide_options_trailing: false,
            hide_document_tabs: false,
            hide_add_image_button: false,
            theme_override: None,
            own_display_scale: false,
            blocked_commands: HashSet::new(),
            blocked_prefixes: Vec::new(),
            allowed_commands: HashSet::new(),
            hidden_panels: HashSet::new(),
            tool_tips: None,
            revision: 0,
        }
    }

    /// Bump the revision after mutating host fields so cached menus and keymaps rebuild.
    pub fn bump(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    /// True if command `id` is blocked by the embedding host.
    pub fn is_command_blocked(&self, id: &str) -> bool {
        if self.allowed_commands.contains(id) {
            return false;
        }
        self.blocked_commands.contains(id) || self.blocked_prefixes.iter().any(|prefix| id.starts_with(prefix.as_str()))
    }

    /// True if dock panel `id` is hidden by the embedding host.
    pub fn is_panel_hidden(&self, id: &str) -> bool {
        self.hidden_panels.contains(id)
    }
}

impl PhotocraftApp {
    /// Pin a host-supplied [`HostTheme`] onto PhotoCraft (both the `craft` runtime tokens and
    /// PhotoCraft's legacy `theme::Tokens` + `egui::Visuals`) without clobbering the host's
    /// `egui::ThemePreference`.
    pub fn set_host_theme(&mut self, ctx: &egui::Context, theme: HostTheme) {
        let mut root = crate::app::framework::base_root().mode(if theme.dark { ModeChoice::Dark } else { ModeChoice::Light });
        if let Some(sizes) = &theme.sizes {
            root.sizes = Arc::clone(sizes);
        }
        let resolved = resolve_sized(&theme.def, root.appearance(ctx), None, &root.sizes);
        let app_theme = crate::theme::AppTheme::resolved(Arc::clone(&theme.def), theme.dark, &resolved);
        self.host.theme_override = Some(theme);
        self.host.bump();
        self.ui.theme = app_theme;
        crate::theme::apply_embedded(ctx, &self.ui.theme);
        ctx.request_repaint();
    }

    /// Close any currently open dock panels listed in [`HostProfile::hidden_panels`] so non-host
    /// panels (such as `patterns`, `layerComps`, `timeline`, etc.) never appear in the dock.
    pub fn close_hidden_panels(&mut self) {
        if self.host.hidden_panels.is_empty() {
            return;
        }
        // Only emit Close actions for panels currently present in the layout; passing an already-closed
        // panel into `apply_all` would reject the entire batch atomically.
        let actions: Vec<Action<String>> = self
            .host
            .hidden_panels
            .iter()
            .filter(|id| self.ui.docking.layout().contains(*id))
            .map(|id| Action::close(id.clone()))
            .collect();
        if !actions.is_empty() {
            let _ = crate::panel_docking::apply(self, actions);
        }
        if self.ui.flyout.as_deref().is_some_and(|id| self.host.is_panel_hidden(id)) {
            self.ui.flyout = None;
        }
    }
}
