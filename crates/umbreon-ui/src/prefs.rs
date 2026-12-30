//! What can be chosen in the settings window: Noctalia's settings by their own names, places and texts, those that mean
//! something on Windows, and a few of Umbreon's.
//!
//! One table says everything. `on(S::Animate)`, `num(S::Thickness)` and the like give what is chosen now, from the thread that
//! draws only: what is slow takes a copy with it.
use crate::icons;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write;

/// What is chosen among: its name in the file, its name on screen.
type Options = &'static [(&'static str, &'static str)];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Toggle(bool),
    /// Side by side, or as a list that opens. The one that is chosen at first.
    Side(Options, usize),
    Drop(Options, usize),
    /// Those of `theme`, by number.
    Palettes,
    Schemes,
    /// A palette people share, chosen in a window of its own.
    Shared,
    /// From, to, by steps of, at first, and what follows the number.
    Slider(f32, f32, f32, f32, &'static str),
    Stepper(f32, f32, f32, f32, &'static str),
    /// What it is without anything written.
    Text(&'static str),
    Folder,
    /// A picture file, chosen in Windows' own window.
    Picture,
    /// The names of what is on a part of the bar.
    Lane(&'static [&'static str]),
    /// Each of these is wanted or not: the names kept are those that are not.
    Boxes(Options),
    /// Something to do.
    Push(&'static str),
}

/// How a setting is kept.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kept {
    /// In `noctalia.toml`.
    Here,
    /// Another part of the program keeps it: the window shows what it says.
    Elsewhere,
}

pub struct Entry {
    pub section: usize,
    pub group: &'static str,
    /// Its place in Noctalia's own file: "bar.default.thickness".
    pub path: &'static str,
    pub label: &'static str,
    pub about: &'static str,
    pub kind: Kind,
    pub kept: Kept,
    pub advanced: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Value {
    On(bool),
    Pick(usize),
    Num(f32),
    Text(String),
    List(Vec<String>),
    None,
}

macro_rules! table {
    ($($section:literal, $group:literal { $($name:ident $kept:ident $path:literal, $label:literal, $about:literal, $kind:expr $(, $adv:ident)?;)* })*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u8)]
        pub enum S { $($($name,)*)* }
        pub static ENTRIES: &[Entry] = &[$($(Entry {
            section: $section, group: $group, path: $path, label: $label, about: $about, kind: $kind, kept: Kept::$kept, advanced: false $(|| stringify!($adv).len() > 0)?,
        },)*)*];
        pub const ALL: &[S] = &[$($(S::$name,)*)*];
    };
}

/// Name in commands, icon, name on screen. The order is Noctalia's.
pub const SECTIONS: [(&str, char, &str); 13] = [
    ("appearance", icons::ADJUSTMENTS_HORIZONTAL, "Appearance"),
    ("wallpaper", icons::PAINT, "Wallpaper"),
    ("panels", icons::LAYOUT_BOTTOMBAR, "Panels"),
    ("launcher", icons::ROCKET, "Launcher"),
    ("control-center", icons::ADJUSTMENTS, "Control Center"),
    ("notifications", icons::BELL, "Notifications"),
    ("osd", icons::MESSAGE_CIRCLE, "OSD"),
    ("screenshot", icons::SCREENSHOT, "Screenshot"),
    ("shell", icons::APP_WINDOW, "Shell"),
    ("services", icons::STACK_2, "Services"),
    ("power", icons::BOLT, "Power"),
    ("umbreon", icons::UMBRIEL, "Umbreon"),
    ("bar", icons::CROP_3_2, "Bar: default"),
];
/// The section of what is Umbreon's own.
pub const UMBREON: usize = 11;

const PLACES: Options = &[
    ("top_right", "Top Right"),
    ("top_left", "Top Left"),
    ("top_center", "Top Center"),
    ("bottom_right", "Bottom Right"),
    ("bottom_left", "Bottom Left"),
    ("bottom_center", "Bottom Center"),
    ("center_right", "Center Right"),
    ("center_left", "Center Left"),
    ("center", "Center"),
];
const NOTE_PLACES: Options = PLACES.split_at(6).0;
const PANEL_PLACES: Options = &[
    ("auto", "Follow Bar"),
    ("top_right", "Top Right"),
    ("top_left", "Top Left"),
    ("top_center", "Top Center"),
    ("bottom_right", "Bottom Right"),
    ("bottom_left", "Bottom Left"),
    ("bottom_center", "Bottom Center"),
    ("center_right", "Center Right"),
    ("center_left", "Center Left"),
    ("center", "Center"),
];
const PLACEMENT: Options = &[("attached", "Attached"), ("floating", "Floating")];
/// The colours of the theme by their roles; the first one leaves things as they are.
const COLOURS_OR: Options = &[
    ("default", "Default"),
    ("primary", "Primary"),
    ("on_primary", "On Primary"),
    ("primary_container", "Primary Container"),
    ("on_primary_container", "On Primary Container"),
    ("secondary", "Secondary"),
    ("on_secondary", "On Secondary"),
    ("secondary_container", "Secondary Container"),
    ("on_secondary_container", "On Secondary Container"),
    ("tertiary", "Tertiary"),
    ("on_tertiary", "On Tertiary"),
    ("error", "Error"),
    ("on_error", "On Error"),
    ("surface", "Surface"),
    ("on_surface", "On Surface"),
    ("on_surface_variant", "On Surface Variant"),
    ("surface_container_low", "Surface Container Low"),
    ("surface_container", "Surface Container"),
    ("outline_variant", "Outline Variant"),
    ("hover", "Hover"),
    ("on_hover", "On Hover"),
];
/// The pages of the control centre that may go. Home stays.
const TAB_NAMES: Options = &[
    ("media", "Media"),
    ("audio", "Audio"),
    ("monitor", "Monitor"),
    ("system", "System"),
    ("power", "Power"),
    ("network", "Network"),
    ("bluetooth", "Bluetooth"),
    ("weather", "Weather"),
    ("calendar", "Calendar"),
    ("notifications", "Notifications"),
];
const COLOURS: Options = COLOURS_OR.split_at(1).1;
/// How something is pasted, as `clip::hand_over` counts it.
const PASTES: Options = &[("off", "Off"), ("auto", "Auto"), ("ctrl_v", "Ctrl+V"), ("ctrl_shift_v", "Ctrl+Shift+V"), ("shift_insert", "Shift+Insert")];
const OUTLINE: Kind = Kind::Drop(COLOURS, 17);
const NO_COLOUR: Kind = Kind::Drop(COLOURS_OR, 0);
const UNIT: (f32, f32, f32) = (0.0, 1.0, 0.01);
const fn unit(v: f32) -> Kind {
    Kind::Slider(UNIT.0, UNIT.1, UNIT.2, v, "")
}
const YES: Kind = Kind::Toggle(true);
const NO: Kind = Kind::Toggle(false);

table! {
    0, "Theme" {
        Mode Elsewhere "theme.mode", "Theme Mode", "Choose Dark, Light, or Auto based on time of day; also applies to Windows' own apps", Kind::Side(&[("dark", "Dark"), ("light", "Light"), ("auto", "Auto")], 0);
        Source Elsewhere "theme.source", "Palette Source", "Where to derive the color palette from", Kind::Side(&[("builtin", "Built-In"), ("wallpaper", "Wallpaper"), ("community", "Community")], 0);
        Builtin Elsewhere "theme.builtin", "Built-In Palette", "Choose a palette from the bundled catalog", Kind::Palettes;
        Scheme Elsewhere "theme.wallpaper_scheme", "Wallpaper Generation Scheme", "Choose how wallpaper colors are converted into a palette", Kind::Schemes;
        Community Elsewhere "theme.community_palette", "Community Palette", "Choose a palette from the community catalog", Kind::Shared;
        PureBlack Here "theme.pure_black_dark", "Pure Black", "Anchor dark surfaces to true black, preventing banding on OLED panels (dark mode only)", NO;
        ShellMode Here "theme.shell_mode", "Shell Theme Mode", "Pin Umbreon's own light or dark mode; Follow keeps it in sync with Theme Mode", Kind::Side(&[("follow", "Follow"), ("dark", "Dark"), ("light", "Light")], 0);
        SyncApps Here "theme.sync_color_scheme", "Sync App Color Scheme", "Set the system dark/light preference read by browsers and other apps to follow Theme Mode", YES;
    }
    0, "Interface" {
        Corners Here "shell.corner_radius_scale", "Corner Roundness", "Scale corner radius across shell UI containers and controls", Kind::Slider(0.0, 2.0, 0.05, 1.0, "");
        Crosses Here "shell.show_close_buttons", "Show Close Buttons", "Show close buttons on panels, notification toasts, popups, dialogs, and the settings window", YES;
    }
    0, "Accessibility" {
        UiScale Here "accessibility.ui_scale", "UI Scale", "Scale the entire interface up or down", Kind::Slider(0.5, 2.5, 0.05, 1.0, "");
        TypeScale Here "accessibility.font_scale", "Font Scale", "Make all shell text larger or smaller without changing icons or spacing", Kind::Slider(0.7, 1.4, 0.05, 1.0, "");
        Contrast Here "accessibility.high_contrast", "High Contrast", "Increase contrast by pushing surface and background colors towards extreme values", NO;
    }
    0, "Motion" {
        Animate Here "shell.animation.enabled", "Animations", "Enable or disable UI animations", YES;
        Speed Here "shell.animation.speed", "Animation Speed", "Speed multiplier for all animations", Kind::Slider(0.1, 4.0, 0.05, 1.0, "");
    }
    0, "Borders" {
        ButtonBorders Here "shell.button_borders", "Button Borders", "Draw outlines around buttons throughout the shell", YES;
        InputBorders Here "shell.input_borders", "Input Borders", "Draw outlines around text fields and other inputs throughout the shell", YES;
        PopupBorders Here "shell.popup_borders", "Popup Borders", "Draw outlines around popups and dropdowns", YES;
        CardBorders Here "shell.card_borders", "Card Borders", "Draw outlines around section cards inside panels and the settings window", YES;
    }
    0, "Effects" {
        ShadowAlpha Here "shell.shadow.alpha", "Shadow Opacity", "Global surface shadow opacity", unit(0.55), advanced;
        ShadowWay Here "shell.shadow.direction", "Shadow Direction", "Direction the shadow is cast from surfaces", Kind::Drop(&[("center", "Center"), ("down", "Down"), ("up", "Up"), ("left", "Left"), ("right", "Right"), ("down_left", "Down Left"), ("down_right", "Down Right"), ("up_left", "Up Left"), ("up_right", "Up Right")], 1), advanced;
        PopupShadows Here "shell.popup_shadows", "Popup Shadows", "Draw drop shadows behind popups and dropdowns", YES;
    }
    1, "General" {
        Fill Elsewhere "wallpaper.fill_mode", "Fill Mode", "How wallpapers fit the screen", Kind::Side(&crate::wall::FILLINGS, 1);
    }
    1, "Fill" {
        WallInk Here "wallpaper.fill_color", "Fill Color", "Solid color shown behind image in uncovered areas; Default leaves the one of Windows", NO_COLOUR;
    }
    1, "Directories" {
        WallFolder Here "wallpaper.directory", "Wallpaper Directory", "Folder containing wallpapers; leave empty to use the standard Pictures folder", Kind::Folder;
        WallLight Here "wallpaper.directory_light", "Light Mode Directory", "Wallpaper folder used in light theme mode; leave empty to use the one above", Kind::Folder;
        WallDark Here "wallpaper.directory_dark", "Dark Mode Directory", "Wallpaper folder used in dark theme mode; leave empty to use the one above", Kind::Folder;
    }
    1, "Automation" {
        Rotate Here "wallpaper.automation.enabled", "Automatic Rotation", "Cycle wallpapers automatically on a timer", NO;
        RotateEvery Here "wallpaper.automation.interval_seconds", "Rotation Interval", "Seconds between wallpaper changes", Kind::Stepper(1.0, 86400.0, 60.0, 300.0, "s");
        RotateOrder Here "wallpaper.automation.order", "Order", "Pick wallpapers randomly or alphabetically", Kind::Side(&[("random", "Random"), ("alphabetical", "Alphabetical")], 0);
        RotateDeep Here "wallpaper.automation.recursive", "Include Subfolders", "Search nested folders for wallpapers", YES;
        RotatePause Here "wallpaper.automation.pause_on_fullscreen", "Pause in Fullscreen", "Hold rotation while a window is fullscreen", NO;
    }
    2, "Effects" {
        Glass Here "shell.panel.transparency_mode", "Transparency", "Panel glass style, including floating panel opacity and card translucency", Kind::Side(&[("solid", "Solid"), ("soft", "Soft"), ("glass", "Glass")], 0);
        PanelBorders Here "shell.panel.borders", "Borders", "Draw an outline on floating panels", YES;
        PanelInk Here "shell.panel.border_color", "Border Color", "Outline color for floating panels; it follows the active theme", OUTLINE;
        PanelLine Here "shell.panel.border_width", "Border Width", "Outline width for floating panels in pixels, 0 hides the stroke", Kind::Slider(0.0, 20.0, 0.5, 1.0, "px");
        PanelShadow Here "shell.panel.shadow", "Shadow", "Cast the global surface shadow from panel surfaces", YES;
        ListFill Here "shell.panel.list_item_background", "List Item Background", "Draw a rounded background behind each launcher and clipboard list item", NO;
        FloatGap Here "shell.panel.floating_offset", "Floating Offset", "Gap in pixels between a floating panel and the edge of the bar or the screen", Kind::Stepper(0.0, 100.0, 1.0, 8.0, "px");
    }
    2, "Clipboard" {
        ClipAt Here "shell.panel.clipboard_placement", "Placement", "Choose whether the clipboard attaches to the bar or floats at a chosen screen position", Kind::Side(PLACEMENT, 1);
        ClipSpot Here "shell.panel.clipboard_position", "Screen Position", "Screen position for the clipboard panel; attached, only the left and right ends of the bar count", Kind::Drop(PANEL_PLACES, 9);
    }
    2, "Wallpaper" {
        WallAt Here "shell.panel.wallpaper_placement", "Placement", "Choose whether the wallpaper picker attaches to the bar or floats at a chosen screen position", Kind::Side(PLACEMENT, 0);
        WallSpot Here "shell.panel.wallpaper_position", "Screen Position", "Screen position for the wallpaper picker; attached, only the left and right ends of the bar count", Kind::Drop(PANEL_PLACES, 0);
        WallNames Here "shell.panel.wallpaper_show_names", "Show File Names", "Caption each thumbnail with its file name in the wallpaper picker.", YES;
    }
    3, "Launcher" {
        LauncherAt Here "shell.panel.launcher_placement", "Placement", "Choose whether the launcher attaches to the bar or floats at a chosen screen position", Kind::Side(PLACEMENT, 1);
        LauncherSpot Here "shell.panel.launcher_position", "Screen Position", "Screen position for the launcher; attached, only the left and right ends of the bar count", Kind::Drop(PANEL_PLACES, 9);
        SearchAt Here "shell.launcher.search_position", "Toolbar Position", "Place the launcher toolbar at the top or bottom", Kind::Side(&[("top", "Top"), ("bottom", "Bottom")], 1);
        LaunchPaste Here "shell.launcher.auto_paste", "Auto-Paste", "After calculator, emoji, and other copy activations, paste into the focused window", Kind::Drop(PASTES, 1);
        Sign Here "shell.launcher.provider_prefix", "Common Prefix Character", "Common prefix character used to trigger all provider prefixes (e.g. /)", Kind::Text("/"), advanced;
        LauncherWidth Here "shell.launcher.width", "Launcher Width", "Set the launcher panel width", Kind::Slider(560.0, 1100.0, 10.0, 760.0, "px");
        View Here "shell.launcher.default_view", "Default View", "Choose the view shown when the launcher opens without a search", Kind::Drop(&[("recent", "Recent"), ("pinned", "Pinned"), ("all", "All"), ("categories", "Categories")], 0);
        KindIcons Here "shell.launcher.category_icons_only", "Category Icons Only", "Show only icons for application and provider categories, with full names in hover tooltips", NO;
        NavLabels Here "shell.launcher.show_navigation_labels", "Show Navigation Labels", "Show text beside the Recent, Pinned, All, Categories, and Providers icons when space allows", YES;
        SettingsButton Here "shell.launcher.show_settings_button", "Show Settings Button", "Show a shortcut to the settings", YES;
        SessionButton Here "shell.launcher.show_session_button", "Show Session Button", "Show a shortcut to the configured session actions", YES;
    }
    3, "Display" {
        AppIcons Here "shell.launcher.show_icons", "Show App Icons", "Show application icons in launcher results", YES;
        Grid Elsewhere "shell.launcher.app_grid", "Grid View", "Show grid-capable provider results and the provider overview as an icon grid instead of rows", NO;
        Compact Here "shell.launcher.compact", "Compact Rows", "Use smaller icons and tighter result rows", NO;
    }
    3, "Behavior" {
        Rates Here "shell.launcher.fetch_exchange_rates", "Currency Exchange Conversion", "Fetch rates from third party online sources", YES;
    }
    3, "History" {
        TrackUsage Here "shell.launcher.track_usage", "Track Usage", "Record launcher history for Recent and usage-based sorting", YES;
        SortByUsage Elsewhere "shell.launcher.sort_by_usage", "Sort by Usage", "Prioritize frequently used results in normal browsing and search", YES;
    }
    4, "Panel" {
        ControlAt Here "shell.panel.control_center_placement", "Placement", "Choose whether Control Center attaches to the bar or floats at a chosen screen position", Kind::Side(PLACEMENT, 0);
        ControlSpot Here "shell.panel.control_center_position", "Screen Position", "Screen position for Control Center; attached, only the left and right ends of the bar count", Kind::Drop(PANEL_PLACES, 0);
        HiddenTabs Here "control_center.hidden_tabs", "Control Center Tabs", "Choose which tabs appear in Control Center; unchecked tabs are hidden", Kind::Boxes(TAB_NAMES);
    }
    4, "Calendar" {
        WeekNums Here "control_center.calendar.show_week_numbers", "Week Numbers", "Show ISO 8601 week numbers alongside the calendar grid", NO;
    }
    4, "Home" {
        ShortcutLabels Here "control_center.show_shortcut_labels", "Show Shortcut Labels", "Display text labels under shortcut icons in the home tab", YES;
        HomeSession Here "control_center.show_session_button", "Show Header Session Button", "Show the session-actions button in the Home tab header", YES;
        AvatarRing Here "control_center.show_avatar_border", "Show Avatar Border", "Show the accent ring around the Home tab avatar", YES;
        Avatar Here "control_center.avatar", "Profile Picture", "Picture shown in the Control Center and the launcher; leave empty to use the Windows account picture", Kind::Picture;
    }
    5, "General" {
        NoteApp Here "notification.show_app_name", "Show App Name", "Show the sending application's name in notification toasts", YES;
        NoteButtons Here "notification.show_actions", "Show Action Buttons", "Show action buttons in notification toasts; when disabled, clicking the toast triggers its default action", YES;
        NoteLine Here "notification.show_progress_bar", "Show Progress Bar", "Show the progress bar on notification toasts for the remaining timeout, and as a static accent on persistent critical toasts", YES;
        NoteClose Here "notification.collapse_on_dismiss", "Collapse on Dismiss", "Slide remaining toasts to close gaps when one is dismissed", YES;
    }
    5, "Toasts" {
        NoteNewest Here "notification.newest_on_edge", "Newest Toast on Edge", "Place each new toast against the screen edge of its position and push older toasts away, instead of appending it at the far end of the stack", NO;
        NoteWide Here "notification.width", "Width", "Toast width in pixels before scaling", Kind::Slider(240.0, 500.0, 10.0, 360.0, "px");
        NotePlace Here "notification.position", "Screen Position", "Screen position for notification toasts", Kind::Drop(NOTE_PLACES, 0);
        NoteScale Here "notification.scale", "Size", "Scale notification toasts relative to the shell UI scale (1.0 keeps the default size)", Kind::Slider(0.5, 2.5, 0.05, 1.0, "");
        NoteX Here "notification.offset_x", "Horizontal Margin", "Absolute horizontal margin from the screen or bar edge", Kind::Stepper(0.0, 200.0, 1.0, 20.0, "px");
        NoteY Here "notification.offset_y", "Vertical Margin", "Absolute vertical margin from the screen or bar edge", Kind::Stepper(0.0, 200.0, 1.0, 8.0, "px");
        NoteMost Here "notification.max_visible", "Max Visible Toasts", "Maximum number of notification toasts visible on screen at once (0 to fill all available space)", Kind::Stepper(0.0, 20.0, 1.0, 0.0, "");
        NoteAlpha Here "notification.background_opacity", "Background Opacity", "Background opacity of notification toasts", unit(0.97);
        NoteBorder Here "notification.border", "Border", "Draw an outline around notification toasts", YES;
        NoteInk Here "notification.border_color", "Border Color", "Color role for the notification toast outline", OUTLINE;
        NoteEdge Here "notification.border_width", "Border Width", "Outline width of notification toasts in pixels; 0 hides the outline", Kind::Slider(0.0, 6.0, 0.5, 1.0, "px");
        NoteFollow Here "notification.follow_focused_output", "Follow Focused Output", "Show new notification toasts on the focused monitor", NO;
    }
    5, "History" {
        NoteGroup Here "notification.group_by_app", "Group by Application", "Group notifications in the history tab by application", YES;
        NoteKeep Here "notification.keep_dismissed_in_history", "Keep Dismissed Notifications", "Keep notifications in history after their toasts are dismissed", YES;
        NoteHours Here "notification.history_retention_hours", "Retention Period", "Automatically remove notification history entries older than the specified number of hours (0 to keep forever)", Kind::Stepper(0.0, 8760.0, 1.0, 0.0, "h");
    }
    6, "OSD" {
        Osd Here "osd.enabled", "Enable OSD", "Master switch for all OSD popups; when off no OSD is shown", YES;
        OsdWay Here "osd.orientation", "Orientation", "Layout direction for OSD popups", Kind::Side(&[("horizontal", "Horizontal"), ("vertical", "Vertical")], 0);
        OsdPlace Here "osd.position", "Screen Position", "Screen position for OSD popups", Kind::Drop(PLACES, 2);
        OsdTall Here "osd.position_vertical", "Vertical Position", "Screen position when slider orientation is vertical", Kind::Drop(PLACES, 2);
        OsdDelay Here "osd.hide_delay_ms", "Hide Delay", "How long an OSD popup remains visible before hiding", Kind::Stepper(250.0, 10000.0, 50.0, 1400.0, "ms");
        OsdScale Here "osd.scale", "Scale", "Scale OSD popups relative to the shell UI scale (1.0 keeps the default size)", Kind::Slider(0.5, 2.5, 0.05, 1.0, "");
        OsdX Here "osd.offset_x", "Horizontal Margin", "Absolute horizontal margin from the screen edge", Kind::Stepper(0.0, 200.0, 1.0, 20.0, "px");
        OsdY Here "osd.offset_y", "Vertical Margin", "Absolute vertical margin from the screen edge", Kind::Stepper(0.0, 200.0, 1.0, 8.0, "px");
        OsdAlpha Here "osd.background_opacity", "Background Opacity", "Background opacity of OSD popups", unit(0.97);
        OsdBorder Here "osd.border", "Border", "Draw an outline around OSD popups", YES;
        OsdInk Here "osd.border_color", "Border Color", "Color role for the OSD popup outline", OUTLINE;
        OsdEdge Here "osd.border_width", "Border Width", "Outline width of OSD popups in pixels; 0 hides the outline", Kind::Slider(0.0, 6.0, 0.5, 1.0, "px");
        OsdFollow Here "osd.follow_focused_output", "Follow Focused Output", "Show new OSD popups on the focused monitor; visible popups stay where they appeared", NO;
    }
    6, "Kinds" {
        OsdVolume Here "osd.kinds.volume_output", "Output Volume", "Show an OSD popup when output (speaker) volume changes", YES;
        OsdMic Here "osd.kinds.volume_input", "Input Volume", "Show an OSD popup when input (microphone) volume changes; some programs change it by themselves all the time", NO;
        OsdLight Here "osd.kinds.brightness", "Brightness", "Show an OSD popup when display brightness changes", YES;
        OsdWifi Here "osd.kinds.wifi", "Wi-Fi", "Show an OSD popup when Wi-Fi is toggled", YES;
        OsdBlue Here "osd.kinds.bluetooth", "Bluetooth", "Show an OSD popup when Bluetooth is toggled", YES;
        OsdPower Here "osd.kinds.power_profile", "Power Profile", "Show an OSD popup when the power profile changes", YES;
        OsdAwake Here "osd.kinds.caffeine", "Caffeine", "Show an OSD popup when the caffeine (idle inhibitor) state changes", YES;
        OsdNight Here "osd.kinds.nightlight", "Night Light", "Show an OSD popup when night light is toggled", YES;
        OsdQuiet Here "osd.kinds.dnd", "Do Not Disturb", "Show an OSD popup when Do Not Disturb is toggled", YES;
        OsdLocks Here "osd.kinds.lock_keys", "Lock Keys", "Show OSD popups for Caps Lock, Num Lock, and Scroll Lock changes", YES;
        OsdLayout Here "osd.kinds.keyboard_layout", "Keyboard Layout", "Show an OSD popup when the input keyboard layout changes", YES;
        OsdMedia Here "osd.kinds.media", "Now Playing", "Show an OSD popup when a new track starts playing", YES;
    }
    7, "Capture" {
        ShotAsk Here "shell.screenshot.confirm_region", "Confirm Region", "After drawing a region, keep the overlay open until you confirm with Enter or Space", NO;
        ShotHint Here "shell.screenshot.show_region_hint", "Show Region Hint", "Show the keys that confirm or cancel while confirming a region", YES;
        ShotAgain Here "shell.screenshot.remember_last_region", "Remember Last Region", "Pre-select the last region (including after cancel) on the next region screenshot", NO;
        ShotPointer Here "shell.screenshot.show_cursor", "Show Cursor", "Include the mouse pointer in screenshots", NO;
        ShotBorder Here "shell.screenshot.region_border_width", "Region Border Width", "Width of the border around the selected region", Kind::Slider(0.0, 20.0, 0.5, 2.0, "px");
        ShotDim Here "shell.screenshot.region_dim_opacity", "Region Dim Opacity", "Opacity of the darkened area around the selected region", unit(0.65);
        ShotSize Here "shell.screenshot.show_region_dimensions", "Show Region Dimensions", "Show the size badge while resizing or moving a region", YES;
    }
    7, "Annotation" {
        Annotate Here "shell.screenshot.annotate", "Annotate Before Delivering", "Open the annotation editor on every screenshot; Done applies the save and clipboard settings", NO;
    }
    7, "Output" {
        ShotCopy Here "shell.screenshot.copy_to_clipboard", "Copy to Clipboard", "Place the captured PNG on the clipboard selection", YES;
        ShotSave Here "shell.screenshot.save_to_file", "Save to File", "Write screenshots to the output directory", YES;
        ShotFolder Here "shell.screenshot.directory", "Output Directory", "Folder for saved screenshot files; leave empty to use the standard Pictures folder", Kind::Folder;
        ShotFormat Here "shell.screenshot.format", "File Format", "File format for saved screenshots; clipboard copies are always PNG", Kind::Side(&[("png", "PNG"), ("jpeg", "JPEG")], 0);
        ShotFine Here "shell.screenshot.quality", "Quality", "Compression quality for JPEG files", Kind::Slider(1.0, 100.0, 1.0, 90.0, "");
        ShotKind Here "shell.screenshot.append_mode_suffix", "Append Mode Suffix", "Append a capture-mode suffix such as -region, -annotated or -fullscreen to saved filenames", YES;
        ShotForget Here "shell.screenshot.delete_clears_clipboard", "Delete Clears Clipboard", "Delete in the saved notification also removes the capture from the clipboard and its history", YES;
        ShotName Here "shell.screenshot.filename_pattern", "Filename Pattern", "strftime pattern without extension (it is added)", Kind::Text("screenshot_%Y%m%d_%H%M%S"), advanced;
    }
    8, "General" {
        Offline Here "shell.offline_mode", "Offline Mode", "Block all outgoing network requests of Umbreon: weather, exchange rates and shared palettes", NO;
        Readline Here "shell.readline_shortcuts", "Readline Shortcuts", "Use readline-style shortcuts in every text field (Ctrl+A moves to the start of the line instead of selecting all; Ctrl+E, Ctrl+U, Ctrl+K and Ctrl+W too)", NO;
        RoundAvatar Here "shell.circular_avatar", "Circular Avatar", "Use circular avatars in the launcher and Control Center; disable to follow the shell's corner roundness", YES;
        ExpandAll Here "shell.settings_expand_all_groups", "Expand All Settings Groups", "Open every settings group expanded instead of only the first one on each page", NO;
        TimeFormat Here "shell.time_format", "Time Format", "Default time format for shell UI without its own setting", Kind::Text("{:%H:%M}");
        DateFormat Here "shell.date_format", "Date Format", "Default date format for shell UI without its own setting", Kind::Text("%A, %x");
    }
    8, "Screen Corners" {
        Rounds Here "shell.screen_corners.enabled", "Screen Corners", "Round the screen corners with a black overlay", NO;
        RoundSize Here "shell.screen_corners.size", "Corner Size", "Radius of the rounded screen corners in pixels", Kind::Slider(1.0, 100.0, 1.0, 32.0, "px");
    }
    8, "Clipboard" {
        ClipOn Here "shell.clipboard_enabled", "Clipboard", "Enable clipboard history and the clipboard panel", YES;
        ClipMost Here "shell.clipboard_history_max_entries", "History Size", "Maximum unpinned entries kept in clipboard history", Kind::Stepper(10.0, 10000.0, 10.0, 100.0, "");
        ClipAsk Here "shell.clipboard_confirm_clear_history", "Confirm Clear History", "Ask before clearing clipboard history or deleting an unpinned entry from the panel; when off, those actions apply immediately (pinned entries still ask before delete)", YES;
        ClipPaste Here "shell.clipboard_auto_paste", "Clipboard Auto-Paste", "Automatically paste clipboard selections", Kind::Drop(PASTES, 1);
    }
    9, "Audio" {
        Sounds Here "audio.enable_sounds", "Shell Sounds", "Master toggle for shell sound effects", YES;
        SoundVolume Here "audio.enable_volume_sounds", "Volume Sounds", "Play a sound when the output volume changes", YES;
        SoundNotes Here "audio.enable_notification_sounds", "Notification Sounds", "Play a sound when notifications arrive", YES;
        SoundPower Here "audio.enable_power_sounds", "Power Sounds", "Play a sound when the charger connects or disconnects", YES;
        SoundShots Here "audio.enable_screenshot_sounds", "Screenshot Sounds", "Play a sound on screenshot capture", YES;
        SoundLevel Here "audio.sound_volume", "Sound Volume", "Volume for shell sound effects", unit(0.5);
    }
    9, "Location" {
        Place Here "location.address", "Address", "City or address for the weather, as Open-Meteo finds it: \"Paris\", \"Lyon, France\"; leave empty for none", Kind::Text("");
        WeatherOn Here "weather.enabled", "Weather", "Enable the weather service via open-meteo.com", YES;
        ShowPlace Here "shell.show_location", "Show Location", "Show location name in weather widgets", YES;
        WeatherEvery Here "weather.refresh_minutes", "Refresh Interval", "How old the weather may get before it is asked for again (minutes)", Kind::Stepper(5.0, 240.0, 5.0, 30.0, "min");
        DayOwn Here "location.custom_schedule", "Custom Schedule", "Use manual sunrise/sunset times instead of those of your location, for the Auto theme mode and the scheduled brightness", NO;
        Sunrise Here "location.sunrise", "Sunrise", "Manual sunrise time in HH:MM", Kind::Text("07:00");
        Sunset Here "location.sunset", "Sunset", "Manual sunset time in HH:MM", Kind::Text("20:00");
        Fahrenheit Here "location.use_fahrenheit", "Fahrenheit", "Show temperatures in Fahrenheit and wind in mph", NO;
    }
    9, "Brightness" {
        LightCable Here "brightness.enable_ddcutil", "DDC/CI", "Show the brightness of external monitors on the bar; the brightness keys reach them through their cable either way", NO;
        LightLeast Here "brightness.minimum_brightness", "Minimum Brightness", "Prevent the screen from going completely dark", unit(0.0);
        LightAll Here "brightness.sync_all_monitors", "Sync Monitor Brightness", "Sync the brightness of all monitors", NO;
    }
    9, "Scheduled Brightness" {
        LightPlan Here "brightness.enable_scheduled_brightness", "Scheduled Brightness", "Enable automatic brightness changes based on sunrise/sunset schedule", NO;
        LightDay Here "brightness.scheduled_day_brightness", "Day Brightness", "Target brightness level during the day", unit(1.0);
        LightNight Here "brightness.scheduled_night_brightness", "Night Brightness", "Target brightness level at night", unit(0.5);
    }
    10, "Battery" {
        BatWarn Here "battery.warning_threshold", "Battery Warning Threshold", "Battery percentage at or below which the shell sends a low-battery notification and the bar uses its warning color (0 disables)", Kind::Slider(0.0, 100.0, 1.0, 10.0, "%");
    }
    10, "Session Panel" {
        SessionAt Here "shell.panel.session_placement", "Placement", "Choose whether the session panel attaches to the bar or floats at a chosen screen position", Kind::Side(PLACEMENT, 0);
        SessionSpot Here "shell.panel.session_position", "Screen Position", "Screen position for the session panel; attached, only the left and right ends of the bar count", Kind::Drop(PANEL_PLACES, 0);
        SessionGrid Here "shell.session.grid", "Grid Layout", "Display session panel actions in a grid layout", NO;
        SessionColumns Here "shell.session.grid_columns", "Columns", "Number of columns for the grid layout", Kind::Stepper(1.0, 5.0, 1.0, 3.0, "");
        SessionKeys Here "shell.session.show_shortcuts", "Show Shortcuts", "Show or hide the shortcut hints", YES;
    }
    11, "General" {
        BarOn Elsewhere "windows.bar", "Bar", "Show Umbreon's bar in place of Windows' taskbar; needs a restart of Umbreon", YES;
        Admin Elsewhere "windows.admin", "Administrator Rights", "Without them, a window of an administrator in front stops the shortcuts and the mouse; needs a restart of Umbreon", YES;
        NoTitles Elsewhere "windows.no_titles", "Hide Title Bars", "Remove the title bar Windows draws on classic programs, as Umbriel does; programs that draw their own keep it", YES;
        Seamless Elsewhere "windows.seamless_mouse", "Seamless Mouse", "Have the mouse cross from one monitor to the next in a straight line, by their real sizes; they are taken to stand level at the bottom", YES;
        MonitorSizes Elsewhere "windows.monitor_sizes", "Monitor Sizes", "Diagonals in inches, from left to right, such as \"27, 31.5\"; leave empty to use what the monitors say", Kind::Text("");
        OwnFiles Elsewhere "windows.explorer", "Umbreon File Explorer", "Open folders with Umbreon's own file explorer, by its shortcut; off, Windows' Explorer opens instead", YES;
        AtStart Elsewhere "windows.start", "Start with Windows", "Start Umbreon with the session", YES;
    }
    11, "Files" {
        OpenConfig Elsewhere "windows.open_config", "config.toml", "Umbriel's file: shortcuts, layout, gaps, window rules. Read again as soon as it is saved", Kind::Push("Open");
        OpenWindows Elsewhere "windows.open_windows", "windows.toml", "What only makes sense on Windows: programs, exceptions, hot corners", Kind::Push("Open");
        OpenPrefs Elsewhere "windows.open_prefs", "noctalia.toml", "What is chosen in this window, with the names of Noctalia's own file", Kind::Push("Open");
        OpenLog Elsewhere "windows.open_log", "umbreon.log", "What happened since the start, for when something goes wrong", Kind::Push("Open");
    }
    12, "Visibility" {
        BarHide Here "bar.default.auto_hide", "Auto-Hide", "Off keeps the bar visible; On hides it until you move the pointer to the screen edge; Smart shows the bar on an empty workspace and hides it when windows are open", Kind::Side(&[("off", "Off"), ("on", "On"), ("smart", "Smart")], 0);
        BarWait Here "bar.default.auto_hide_delay_ms", "Auto-Hide Delay", "Wait this many milliseconds after the pointer leaves before hiding the bar; 0 hides immediately (On mode only)", Kind::Stepper(0.0, 60000.0, 100.0, 0.0, "ms");
        BarSwitch Here "bar.default.show_on_workspace_switch", "Show on Workspace Switch", "Briefly reveal the bar when the active workspace changes", YES;
        BarRoom Here "bar.default.reserve_space", "Reserve Space", "Push windows away from the bar edge", YES;
    }
    12, "Layout" {
        BarSide Here "bar.default.position", "Position", "Which screen edge the bar sits on", Kind::Side(&[("top", "Top"), ("bottom", "Bottom")], 0);
        Thickness Here "bar.default.thickness", "Thickness", "Bar thickness in pixels", Kind::Slider(10.0, 120.0, 1.0, 34.0, "");
        BarScale Here "bar.default.scale", "Content Scale", "Scale factor for bar content", Kind::Slider(0.5, 4.0, 0.05, 1.0, "");
        BarEnds Here "bar.default.margin_ends", "Ends Margin", "Shortens the bar from both ends along its length, in pixels; set to 0 for a full-width bar", Kind::Stepper(0.0, 2000.0, 1.0, 100.0, "px");
        BarOff Here "bar.default.margin_edge", "Edge Margin", "Gap between the bar and the screen edge it sits on; set to 0 px to sit flush against that edge", Kind::Stepper(0.0, 200.0, 1.0, 0.0, "px");
        BarFar Here "bar.default.margin_opposite_edge", "Opposite Edge Margin", "Extra reserved space on the inward side of the bar, away from the screen edge", Kind::Stepper(0.0, 200.0, 1.0, 0.0, "px");
        BarPad Here "bar.default.padding", "Content Padding", "Padding inside the bar content area", Kind::Slider(0.0, 80.0, 1.0, 14.0, "");
    }
    12, "Shape" {
        BarRadius Here "bar.default.radius", "Corner Radius", "Corner radius of the bar", Kind::Slider(0.0, 80.0, 1.0, 12.0, "");
        BarConcave Here "bar.default.concave_edge_corners", "Concave Edge Corners", "Carve concave notches into two of the bar's corners; with Ends Margin at 0, the corners on the bar's inner edge are carved, otherwise the corners touching the screen edge are carved", YES;
    }
    12, "Effects" {
        BarAlpha Here "bar.default.background_opacity", "Background Opacity", "Background opacity of the bar", unit(1.0);
        BarShadow Here "bar.default.shadow", "Shadow", "Cast the global surface shadow from the bar", YES;
        BarEdge Here "bar.default.border_width", "Border Width", "Inside outline width for the bar", Kind::Slider(0.0, 8.0, 0.5, 0.0, "px");
        BarEdgeInk Here "bar.default.border", "Border Color", "Color role for the bar's outline", OUTLINE;
    }
    12, "Widgets" {
        BarFont Here "bar.default.font_scale", "Font Scale", "Scale factor for text across all widgets on this bar", Kind::Slider(0.2, 2.5, 0.01, 1.0, "");
        BarWeight Here "bar.default.font_weight", "Font Weight", "Default weight for widget labels on this bar", Kind::Side(&[("400", "Regular"), ("500", "Medium"), ("700", "Bold")], 1);
        BarInk Here "bar.default.color", "Widget Color", "Color role for the labels and icons on this bar", NO_COLOUR;
        BarIcons Here "bar.default.icon_color", "Widget Icon Color", "Overrides the widget color for icons on this bar", NO_COLOUR;
        BarGap Here "bar.default.widget_spacing", "Widget Spacing", "Space between bar widgets", Kind::Slider(0.0, 32.0, 1.0, 6.0, "");
        BarGlow Here "bar.default.hover_highlight", "Hover Highlight", "Softly tint the widget under the mouse pointer with its own foreground color", YES;
        BarTips Here "bar.default.show_tooltip", "Show Tooltips", "Show hover tooltips for widgets on this bar", YES;
    }
    12, "Capsules" {
        Capsules Here "bar.default.capsule", "Widget Capsules", "Wrap widgets in capsule backgrounds", NO;
        CapTall Here "bar.default.capsule_thickness", "Capsule Thickness", "Capsule size across the bar as a fraction of the bar thickness (1.0 fills the bar)", Kind::Slider(0.1, 1.0, 0.01, 0.76, "");
        CapRound Here "bar.default.capsule_radius", "Capsule Radius", "Corner radius for widget capsules; 60 always gives a pill, 0 gives square corners", Kind::Slider(0.0, 60.0, 1.0, 60.0, "px");
        CapPad Here "bar.default.capsule_padding", "Capsule Padding", "Padding inside widget capsules", Kind::Slider(0.0, 48.0, 1.0, 6.0, "px");
        CapFill Here "bar.default.capsule_fill", "Capsule Fill", "Default capsule background color role", Kind::Drop(COLOURS, 16);
        CapAlpha Here "bar.default.capsule_opacity", "Capsule Opacity", "Opacity of widget capsule backgrounds", unit(1.0);
        CapInk Here "bar.default.capsule_foreground", "Capsule Foreground", "Default icon and label color role inside capsules", NO_COLOUR;
        CapEdge Here "bar.default.capsule_border", "Capsule Border", "Default capsule outline color role", NO_COLOUR;
        CapLine Here "bar.default.capsule_border_width", "Capsule Border Width", "Thickness of the capsule outline in pixels; only drawn when a capsule border color is set", Kind::Slider(0.0, 8.0, 0.5, 1.0, "px");
    }
    12, "Clock" {
        ClockLook Here "widget.clock.format", "Format", "Time format on the bar; leave empty to use the one of the shell", Kind::Text("");
        ClockTip Here "widget.clock.tooltip_format", "Tooltip Format", "Date and time shown when the pointer rests on the clock; leave empty for none", Kind::Text("");
    }
    12, "Workspaces" {
        PillLabels Here "widget.workspaces.show_labels", "Show Labels", "Show the numbers of the workspaces on their pills", YES;
        PillSize Here "widget.workspaces.pill_scale", "Pill Scale", "Size of the pills", Kind::Slider(0.4, 1.4, 0.05, 1.0, "");
        PillHere Here "widget.workspaces.focused_output_only", "Highlight Focused Monitor Only", "Only highlight the active workspace on the monitor that has the focus; the others show theirs as occupied instead", NO;
        PillOn Here "widget.workspaces.focused_color", "Focused Color", "Color role of the workspace in use", Kind::Drop(COLOURS, 0);
        PillUsed Here "widget.workspaces.occupied_color", "Occupied Color", "Color role of workspaces with windows", Kind::Drop(COLOURS, 4);
        PillFree Here "widget.workspaces.empty_color", "Empty Color", "Color role of workspaces without windows", Kind::Drop(COLOURS, 4);
    }
    12, "Media" {
        TuneArt Here "widget.media.hide_album_art", "Hide Album Art", "Show an icon in place of the cover", NO;
        TuneWho Here "widget.media.hide_artist", "Hide Artist", "Show only the title", NO;
        TuneFirst Here "widget.media.artist_first", "Artist First", "Show the artist before the title", YES;
        TuneWide Here "widget.media.max_length", "Max Length", "Widest the widget gets, in pixels", Kind::Slider(40.0, 800.0, 10.0, 220.0, "px");
        TuneIdle Here "widget.media.hide_when_no_media", "Hide When No Media", "Hide the widget while nothing plays", NO;
    }
    12, "Status Widgets" {
        NetLabel Here "widget.network.show_label", "Network Label", "Show the name of the network beside its icon", YES;
        BlueNone Here "widget.bluetooth.hide_when_no_connected_device", "Hide Bluetooth When Unused", "Hide the Bluetooth widget while no device is connected", NO;
        VolLabel Here "widget.volume.show_label", "Volume Label", "Show the volume as a number", YES;
        VolMute Here "widget.volume.hide_label_when_muted", "Hide Volume Label When Muted", "Show only the icon while the sound is off", NO;
        LightLabel Here "widget.brightness.show_label", "Brightness Label", "Show the brightness as a number", YES;
        BatLabel Here "widget.battery.show_label", "Battery Label", "Show the battery's level as a number", YES;
        BatPlugged Here "widget.battery.hide_when_plugged", "Hide Battery When Charging", "Hide the battery widget while it charges", NO;
        BatFull Here "widget.battery.hide_when_full", "Hide Battery When Full", "Hide the battery widget at 100 %", NO;
        BellNone Here "widget.notifications.hide_when_no_unread", "Hide Notifications When Read", "Hide the bell while no notification is new", NO;
    }
    12, "System Monitor" {
        MonCpu Here "bar.widgets.system_monitor.cpu", "Processor", "Show the processor use", YES;
        MonRam Here "bar.widgets.system_monitor.memory", "Memory", "Show the memory use", YES;
        MonGpu Here "bar.widgets.system_monitor.gpu", "Graphics Card", "Show the graphics card use", YES;
        MonNet Here "bar.widgets.system_monitor.network", "Network", "Show the download and upload speeds", YES;
        MonProcess Here "bar.widgets.system_monitor.process", "Watched Process", "Name of a program to follow on its own, such as \"VALORANT\" or \"chrome.exe\"; all its processes are added up. Leave empty for none", Kind::Text("");
    }
    12, "Widget List" {
        Start Here "bar.default.start", "Start", "Arrange widgets across the bar lanes", Kind::Lane(&["launcher", "wallpaper", "workspaces"]);
        Middle Here "bar.default.center", "Center", "Arrange widgets across the bar lanes", Kind::Lane(&["clock"]);
        End Here "bar.default.end", "End", "Arrange widgets across the bar lanes", Kind::Lane(&["media", "tray", "notifications", "clipboard", "network", "bluetooth", "volume", "brightness", "battery", "control-center", "session"]);
    }
}

/// What can be put on the bar: its name in the file, its icon, its name on screen.
pub const WIDGETS: [(&str, char, &str); 23] = [
    ("battery", icons::BATTERY_4, "Battery"),
    ("bluetooth", icons::BLUETOOTH, "Bluetooth"),
    ("brightness", icons::BRIGHTNESS_HIGH, "Brightness"),
    ("caffeine", icons::CAFFEINE_ON, "Caffeine"),
    ("clipboard", icons::CLIPBOARD, "Clipboard"),
    ("clock", icons::CLOCK, "Clock"),
    ("control-center", icons::NOCTALIA, "Control Center"),
    ("launcher", icons::SEARCH, "Launcher"),
    ("media", icons::MUSIC, "Media"),
    ("network", icons::WIFI, "Network"),
    ("nightlight", icons::NIGHTLIGHT_ON, "Night Light"),
    ("notifications", icons::BELL, "Notifications"),
    ("power-profile", icons::BALANCED, "Power Profile"),
    ("screenshot", icons::SCREENSHOT, "Screenshot"),
    ("session", icons::SHUTDOWN, "Session"),
    ("settings", icons::SETTINGS, "Settings"),
    ("system-monitor", icons::ACTIVITY, "System Monitor"),
    ("theme-mode", icons::SUN, "Theme Mode"),
    ("tray", icons::APPS, "Tray"),
    ("volume", icons::VOLUME_HIGH, "Volume"),
    ("wallpaper", icons::WALLPAPER_SELECTOR, "Wallpaper"),
    ("weather", icons::WEATHER_CLOUD_SUN, "Weather"),
    ("workspaces", icons::LAYOUT_GRID, "Workspaces"),
];

impl S {
    pub fn entry(self) -> &'static Entry {
        &ENTRIES[self as usize]
    }

    pub fn named(path: &str) -> Option<S> {
        ALL.iter().find(|s| s.entry().path == path).copied()
    }

    /// What it is until something else is chosen.
    pub fn first(self) -> Value {
        match self.entry().kind {
            Kind::Toggle(v) => Value::On(v),
            Kind::Side(_, n) | Kind::Drop(_, n) => Value::Pick(n),
            Kind::Slider(.., v, _) | Kind::Stepper(.., v, _) => Value::Num(v),
            Kind::Palettes => Value::Text("Noctalia".into()),
            Kind::Schemes => Value::Text("m3-content".into()),
            Kind::Shared => Value::Text("Oxocarbon".into()),
            Kind::Text(_) | Kind::Folder | Kind::Picture => Value::Text(String::new()),
            Kind::Lane(v) => Value::List(v.iter().map(|s| String::from(*s)).collect()),
            Kind::Boxes(_) => Value::List(Vec::new()),
            Kind::Push(_) => Value::None,
        }
    }
}

/// A number as Noctalia writes it: without decimals where the steps have none.
pub fn number(v: f32, step: f32) -> String {
    let whole = step >= 1.0 && crate::num::floor(step) == step;
    if whole { format!("{}", crate::num::round(v) as i32) } else { format!("{v:.2}") }
}

/// What is chosen.
pub struct Prefs {
    now: Vec<Value>,
    /// What the file says besides, kept as it is.
    rest: Vec<(String, Value)>,
}

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs { now: ALL.iter().map(|s| s.first()).collect(), rest: Vec::new() }
    }
}

impl Prefs {
    pub fn get(&self, s: S) -> &Value {
        &self.now[s as usize]
    }

    /// Takes this if it is of the right kind. True if something changed.
    pub fn put(&mut self, s: S, v: Value) -> bool {
        let v = match (s.entry().kind, v) {
            (Kind::Slider(a, b, ..) | Kind::Stepper(a, b, ..), Value::Num(v)) if v == v => Value::Num(v.clamp(a, b)),
            (Kind::Side(o, _) | Kind::Drop(o, _), Value::Pick(n)) if n < o.len() => Value::Pick(n),
            (Kind::Toggle(_), v @ Value::On(_)) => v,
            (Kind::Text(_) | Kind::Folder | Kind::Picture | Kind::Palettes | Kind::Schemes | Kind::Shared, v @ Value::Text(_)) => v,
            (Kind::Lane(_), v @ Value::List(_)) => v,
            (Kind::Boxes(o), Value::List(l)) => Value::List(o.iter().filter(|o| l.iter().any(|n| n == o.0)).map(|o| o.0.into()).collect()),
            _ => return false,
        };
        let old = &mut self.now[s as usize];
        let other = *old != v;
        *old = v;
        other
    }

    /// Something else than at first.
    pub fn chosen(&self, s: S) -> bool {
        !matches!(s.entry().kind, Kind::Push(_)) && *self.get(s) != s.first()
    }

    /// What a file says: places with dots between, and values. The others go back to what they are at first.
    pub fn take(&mut self, all: Vec<(String, Value)>) {
        for s in ALL.iter().filter(|s| s.entry().kept == Kept::Here) {
            self.now[*s as usize] = s.first();
        }
        self.rest.clear();
        for (path, v) in all {
            let Some(s) = S::named(&path).filter(|s| s.entry().kept == Kept::Here) else {
                self.rest.push((path, v));
                continue;
            };
            let v = match (s.entry().kind, v) {
                (Kind::Side(o, _) | Kind::Drop(o, _), Value::Text(t)) => o.iter().position(|o| o.0 == t).map_or(Value::None, Value::Pick),
                // Some of Noctalia's choices are numbers.
                (Kind::Side(o, _), Value::Num(n)) => o.iter().position(|o| o.0.parse() == Ok(n)).map_or(Value::None, Value::Pick),
                (_, v) => v,
            };
            self.put(s, v);
        }
    }

    /// The file, with only what differs from the start.
    pub fn save(&self) -> String {
        let mut v: Vec<(&str, String)> = Vec::new();
        for s in ALL.iter().filter(|s| s.entry().kept == Kept::Here && self.chosen(**s)) {
            let text = match (s.entry().kind, self.get(*s)) {
                (Kind::Side(o, _) | Kind::Drop(o, _), Value::Pick(n)) if o[*n].0.bytes().all(|b| b.is_ascii_digit()) => o[*n].0.into(),
                (Kind::Side(o, _) | Kind::Drop(o, _), Value::Pick(n)) => quoted(o[*n].0),
                (Kind::Slider(_, _, step, ..) | Kind::Stepper(_, _, step, ..), Value::Num(v)) => number(*v, step),
                (_, v) => written(v),
            };
            v.push((s.entry().path, text));
        }
        v.extend(self.rest.iter().map(|(p, v)| (p.as_str(), written(v))));
        let split = |p: &str| p.rfind('.').map_or((String::new(), p.to_string()), |i| (p[..i].into(), p[i + 1..].into()));
        let mut v: Vec<((String, String), String)> = v.into_iter().map(|(p, t)| (split(p), t)).collect();
        // Stable: what belongs together stays in the order of the window.
        v.sort_by(|a, b| a.0.0.cmp(&b.0.0));
        let mut s = String::from("# Written by Umbreon's settings window, with the names of Noctalia's settings.toml.\r\n");
        let mut table: Option<&str> = None;
        for ((t, key), value) in &v {
            if table != Some(t) {
                if !t.is_empty() {
                    let _ = write!(s, "\r\n[{t}]\r\n");
                }
                table = Some(t);
            }
            let _ = write!(s, "{key} = {value}\r\n");
        }
        s
    }
}

fn quoted(t: &str) -> String {
    let mut s = String::from("\"");
    for c in t.chars() {
        match c {
            '"' | '\\' => {
                s.push('\\');
                s.push(c);
            }
            c if c < ' ' => _ = write!(s, "\\u{:04x}", c as u32),
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

fn written(v: &Value) -> String {
    match v {
        Value::On(v) => format!("{v}"),
        Value::Num(v) => format!("{v}"),
        Value::Text(t) => quoted(t),
        Value::List(l) => {
            let l: Vec<String> = l.iter().map(|t| quoted(t)).collect();
            format!("[{}]", l.join(", "))
        }
        Value::Pick(_) | Value::None => "\"\"".into(),
    }
}

static mut NOW: Option<Prefs> = None;

/// What is chosen now.
pub fn all() -> &'static mut Prefs {
    unsafe { (*(&raw mut NOW)).get_or_insert_with(Prefs::default) }
}

#[cfg(not(test))]
pub fn on(s: S) -> bool {
    matches!(all().get(s), Value::On(true))
}
#[cfg(not(test))]
pub fn num(s: S) -> f32 {
    if let Value::Num(v) = all().get(s) { *v } else { 0.0 }
}
#[cfg(not(test))]
pub fn pick(s: S) -> usize {
    if let Value::Pick(v) = all().get(s) { *v } else { 0 }
}
#[cfg(not(test))]
pub fn list(s: S) -> &'static [String] {
    if let Value::List(v) = all().get(s) { v } else { &[] }
}

// Tests run on several threads: each sees what is there at first, but for what it chose itself with `with`.
#[cfg(test)]
extern crate std;
#[cfg(test)]
std::thread_local! {
    static TRIED: core::cell::RefCell<Vec<(S, Value)>> = const { core::cell::RefCell::new(Vec::new()) };
}
/// Runs `f` with these chosen.
#[cfg(test)]
pub fn with(all: &[(S, Value)], f: impl FnOnce()) {
    TRIED.with(|t| *t.borrow_mut() = all.to_vec());
    f();
    TRIED.with(|t| t.borrow_mut().clear());
}
#[cfg(test)]
fn tried(s: S) -> Value {
    TRIED.with(|t| t.borrow().iter().find(|x| x.0 == s).map_or_else(|| s.first(), |x| x.1.clone()))
}
#[cfg(test)]
pub fn on(s: S) -> bool {
    tried(s) == Value::On(true)
}
#[cfg(test)]
pub fn num(s: S) -> f32 {
    if let Value::Num(v) = tried(s) { v } else { 0.0 }
}
#[cfg(test)]
pub fn pick(s: S) -> usize {
    if let Value::Pick(v) = tried(s) { v } else { 0 }
}
#[cfg(test)]
pub fn list(s: S) -> &'static [String] {
    if let Value::List(v) = tried(s) { v.leak() } else { &[] }
}
/// The name in the file of what is chosen.
pub fn name(s: S) -> &'static str {
    match s.entry().kind {
        Kind::Side(o, _) | Kind::Drop(o, _) => o[pick(s)].0,
        _ => "",
    }
}

/// The text chosen, or what stands for it when there is none.
pub fn text(s: S) -> &'static str {
    let none = if let Kind::Text(t) = s.entry().kind { t } else { "" };
    #[cfg(not(test))]
    if let Value::Text(t) = all().get(s)
        && !t.is_empty()
    {
        return t;
    }
    none
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_holds() {
        for (i, s) in ALL.iter().enumerate() {
            let e = s.entry();
            assert_eq!(*s as usize, i);
            assert!(e.section < SECTIONS.len() && !e.label.is_empty() && !e.about.is_empty(), "{}", e.path);
            assert_eq!(ENTRIES.iter().filter(|o| o.path == e.path).count(), 1, "{} twice", e.path);
            if let Kind::Slider(a, b, step, v, _) | Kind::Stepper(a, b, step, v, _) = e.kind {
                assert!(a <= v && v <= b && step > 0.0, "{}", e.path);
            }
            if let Kind::Lane(v) = e.kind {
                assert!(v.iter().all(|w| WIDGETS.iter().any(|x| x.0 == *w)), "{}", e.path);
            }
        }
        // Groups of a section follow each other.
        for (i, _) in SECTIONS.iter().enumerate() {
            let mut seen: Vec<&str> = Vec::new();
            for e in ENTRIES.iter().filter(|e| e.section == i) {
                if seen.last() != Some(&e.group) {
                    assert!(!seen.contains(&e.group));
                    seen.push(e.group);
                }
            }
            assert!(!seen.is_empty(), "section {i}");
        }
    }

    #[test]
    fn a_file_and_back() {
        let mut p = Prefs::default();
        assert_eq!(p.save().lines().count(), 1);
        p.take(Vec::from([
            ("bar.default.thickness".into(), Value::Num(40.0)),
            ("bar.default.scale".into(), Value::Num(99.0)),
            ("osd.position".into(), Value::Text("bottom_center".into())),
            ("notification.position".into(), Value::Text("nowhere".into())),
            ("bar.default.end".into(), Value::List(Vec::from(["clock".into(), "mediaserver".into()]))),
            ("shell.animation.enabled".into(), Value::Text("yes".into())),
            ("shell.lang".into(), Value::Text("a \"b\" \\".into())),
            ("theme.mode".into(), Value::Text("light".into())),
        ]));
        assert_eq!((p.get(S::Thickness), p.get(S::BarScale)), (&Value::Num(40.0), &Value::Num(4.0)));
        assert_eq!((p.get(S::OsdPlace), p.get(S::NotePlace), p.get(S::Animate)), (&Value::Pick(5), &Value::Pick(0), &Value::On(true)));
        let t = p.save();
        assert!(t.contains("[bar.default]\r\nthickness = 40\r\nscale = 4.00\r\nend = [\"clock\", \"mediaserver\"]\r\n"), "{t}");
        assert!(t.contains("[osd]\r\nposition = \"bottom_center\"\r\n"), "{t}");
        // Unknown here, or kept elsewhere: not lost.
        assert!(t.contains("[shell]\r\nlang = \"a \\\"b\\\" \\\\\"\r\n") && t.contains("[theme]\r\nmode = \"light\"\r\n"), "{t}");
        // What the file does not say any more goes back to the start.
        p.take(Vec::new());
        assert!(ALL.iter().all(|s| !p.chosen(*s)));
    }

    #[test]
    fn numbers() {
        assert_eq!((number(34.0, 1.0).as_str(), number(1.0, 0.05).as_str(), number(0.5, 0.5).as_str()), ("34", "1.00", "0.50"));
    }
}
