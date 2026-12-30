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
        SyncApps Here "theme.sync_color_scheme", "Sync App Color Scheme", "Set the system dark/light preference read by browsers and other apps to follow Theme Mode", YES;
    }
    0, "Interface" {
        Corners Here "shell.corner_radius_scale", "Corner Roundness", "Scale corner radius across shell UI containers and controls", Kind::Slider(0.0, 2.0, 0.05, 1.0, "");
        Crosses Here "shell.show_close_buttons", "Show Close Buttons", "Show close buttons on panels, notification toasts, popups, dialogs, and the settings window", YES;
    }
    0, "Accessibility" {
        UiScale Here "accessibility.ui_scale", "UI Scale", "Scale the entire interface up or down", Kind::Slider(0.5, 2.5, 0.05, 1.0, "");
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
        PopupShadows Here "shell.popup_shadows", "Popup Shadows", "Draw drop shadows behind popups and dropdowns", YES;
    }
    1, "General" {
        Fill Elsewhere "wallpaper.fill_mode", "Fill Mode", "How wallpapers fit the screen", Kind::Side(&crate::wall::FILLINGS, 1);
    }
    1, "Directories" {
        WallFolder Here "wallpaper.directory", "Wallpaper Directory", "Folder containing wallpapers; leave empty to use the standard Pictures folder", Kind::Folder;
    }
    1, "Automation" {
        Rotate Here "wallpaper.automation.enabled", "Automatic Rotation", "Cycle wallpapers automatically on a timer", NO;
        RotateEvery Here "wallpaper.automation.interval_seconds", "Rotation Interval", "Seconds between wallpaper changes", Kind::Stepper(1.0, 86400.0, 60.0, 300.0, "s");
        RotateOrder Here "wallpaper.automation.order", "Order", "Pick wallpapers randomly or alphabetically", Kind::Side(&[("random", "Random"), ("alphabetical", "Alphabetical")], 0);
        RotateDeep Here "wallpaper.automation.recursive", "Include Subfolders", "Search nested folders for wallpapers", YES;
        RotatePause Here "wallpaper.automation.pause_on_fullscreen", "Pause in Fullscreen", "Hold rotation while a window is fullscreen", NO;
    }
    2, "Effects" {
        PanelBorders Here "shell.panel.borders", "Borders", "Draw an outline on floating panels", YES;
        PanelShadow Here "shell.panel.shadow", "Shadow", "Cast the global surface shadow from panel surfaces", YES;
    }
    2, "Wallpaper" {
        WallNames Here "shell.panel.wallpaper_show_names", "Show File Names", "Caption each thumbnail with its file name in the wallpaper picker.", YES;
    }
    3, "Launcher" {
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
    }
    5, "Toasts" {
        NotePlace Here "notification.position", "Screen Position", "Screen position for notification toasts", Kind::Drop(NOTE_PLACES, 0);
        NoteScale Here "notification.scale", "Size", "Scale notification toasts relative to the shell UI scale (1.0 keeps the default size)", Kind::Slider(0.5, 2.5, 0.05, 1.0, "");
        NoteX Here "notification.offset_x", "Horizontal Margin", "Absolute horizontal margin from the screen or bar edge", Kind::Stepper(0.0, 200.0, 1.0, 20.0, "px");
        NoteY Here "notification.offset_y", "Vertical Margin", "Absolute vertical margin from the screen or bar edge", Kind::Stepper(0.0, 200.0, 1.0, 8.0, "px");
        NoteMost Here "notification.max_visible", "Max Visible Toasts", "Maximum number of notification toasts visible on screen at once (0 to fill all available space)", Kind::Stepper(0.0, 20.0, 1.0, 0.0, "");
        NoteAlpha Here "notification.background_opacity", "Background Opacity", "Background opacity of notification toasts", unit(0.97);
        NoteBorder Here "notification.border", "Border", "Draw an outline around notification toasts", YES;
    }
    6, "OSD" {
        Osd Here "osd.enabled", "Enable OSD", "Master switch for all OSD popups; when off no OSD is shown", YES;
        OsdPlace Here "osd.position", "Screen Position", "Screen position for OSD popups", Kind::Drop(PLACES, 2);
        OsdDelay Here "osd.hide_delay_ms", "Hide Delay", "How long an OSD popup remains visible before hiding", Kind::Stepper(250.0, 10000.0, 50.0, 1400.0, "ms");
        OsdScale Here "osd.scale", "Scale", "Scale OSD popups relative to the shell UI scale (1.0 keeps the default size)", Kind::Slider(0.5, 2.5, 0.05, 1.0, "");
        OsdX Here "osd.offset_x", "Horizontal Margin", "Absolute horizontal margin from the screen edge", Kind::Stepper(0.0, 200.0, 1.0, 20.0, "px");
        OsdY Here "osd.offset_y", "Vertical Margin", "Absolute vertical margin from the screen edge", Kind::Stepper(0.0, 200.0, 1.0, 8.0, "px");
        OsdAlpha Here "osd.background_opacity", "Background Opacity", "Background opacity of OSD popups", unit(0.97);
        OsdBorder Here "osd.border", "Border", "Draw an outline around OSD popups", YES;
    }
    6, "Kinds" {
        OsdVolume Here "osd.kinds.volume_output", "Output Volume", "Show an OSD popup when output (speaker) volume changes", YES;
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
        ShotName Here "shell.screenshot.filename_pattern", "Filename Pattern", "strftime pattern without extension (.png is added)", Kind::Text("screenshot_%Y%m%d_%H%M%S"), advanced;
    }
    8, "General" {
        RoundAvatar Here "shell.circular_avatar", "Circular Avatar", "Use circular avatars in the launcher and Control Center; disable to follow the shell's corner roundness", YES;
        ExpandAll Here "shell.settings_expand_all_groups", "Expand All Settings Groups", "Open every settings group expanded instead of only the first one on each page", NO;
        TimeFormat Here "shell.time_format", "Time Format", "Default time format for shell UI without its own setting", Kind::Text("{:%H:%M}");
        DateFormat Here "shell.date_format", "Date Format", "Default date format for shell UI without its own setting", Kind::Text("%A, %x");
    }
    8, "Clipboard" {
        ClipOn Here "shell.clipboard_enabled", "Clipboard", "Enable clipboard history and the clipboard panel", YES;
        ClipMost Here "shell.clipboard_history_max_entries", "History Size", "Maximum unpinned entries kept in clipboard history", Kind::Stepper(10.0, 10000.0, 10.0, 100.0, "");
        ClipAsk Here "shell.clipboard_confirm_clear_history", "Confirm Clear History", "Ask before clearing clipboard history or deleting an unpinned entry from the panel; when off, those actions apply immediately (pinned entries still ask before delete)", YES;
        ClipPaste Here "shell.clipboard_auto_paste", "Clipboard Auto-Paste", "Automatically paste clipboard selections", Kind::Drop(&[("off", "Off"), ("auto", "Auto"), ("ctrl_v", "Ctrl+V"), ("ctrl_shift_v", "Ctrl+Shift+V"), ("shift_insert", "Shift+Insert")], 1);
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
        Fahrenheit Here "location.use_fahrenheit", "Fahrenheit", "Show temperatures in Fahrenheit and wind in mph", NO;
    }
    9, "Brightness" {
        LightCable Here "brightness.enable_ddcutil", "DDC/CI", "Show the brightness of external monitors on the bar; the brightness keys reach them through their cable either way", NO;
        LightLeast Here "brightness.minimum_brightness", "Minimum Brightness", "Prevent the screen from going completely dark", unit(0.0);
        LightAll Here "brightness.sync_all_monitors", "Sync Monitor Brightness", "Sync the brightness of all monitors", NO;
    }
    10, "Session Panel" {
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
    12, "Layout" {
        Thickness Here "bar.default.thickness", "Thickness", "Bar thickness in pixels", Kind::Slider(10.0, 120.0, 1.0, 34.0, "");
        BarScale Here "bar.default.scale", "Content Scale", "Scale factor for bar content", Kind::Slider(0.5, 4.0, 0.05, 1.0, "");
        BarEnds Here "bar.default.margin_ends", "Ends Margin", "Shortens the bar from both ends along its length, in pixels; set to 0 for a full-width bar", Kind::Stepper(0.0, 2000.0, 1.0, 100.0, "px");
        BarPad Here "bar.default.padding", "Content Padding", "Padding inside the bar content area", Kind::Slider(0.0, 80.0, 1.0, 14.0, "");
    }
    12, "Shape" {
        BarRadius Here "bar.default.radius", "Corner Radius", "Corner radius of the bar", Kind::Slider(0.0, 80.0, 1.0, 12.0, "");
        BarConcave Here "bar.default.concave_edge_corners", "Concave Edge Corners", "Carve concave notches into two of the bar's corners; with Ends Margin at 0, the corners on the bar's inner edge are carved, otherwise the corners touching the screen edge are carved", YES;
    }
    12, "Effects" {
        BarAlpha Here "bar.default.background_opacity", "Background Opacity", "Background opacity of the bar", unit(1.0);
        BarShadow Here "bar.default.shadow", "Shadow", "Cast the global surface shadow from the bar", YES;
    }
    12, "Widgets" {
        BarFont Here "bar.default.font_scale", "Font Scale", "Scale factor for text across all widgets on this bar", Kind::Slider(0.2, 2.5, 0.01, 1.0, "");
        BarGap Here "bar.default.widget_spacing", "Widget Spacing", "Space between bar widgets", Kind::Slider(0.0, 32.0, 1.0, 6.0, "");
        BarGlow Here "bar.default.hover_highlight", "Hover Highlight", "Softly tint the widget under the mouse pointer with its own foreground color", YES;
        BarTips Here "bar.default.show_tooltip", "Show Tooltips", "Show hover tooltips for widgets on this bar", YES;
    }
    12, "Capsules" {
        Capsules Here "bar.default.capsule", "Widget Capsules", "Wrap widgets in capsule backgrounds", NO;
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
pub const WIDGETS: [(&str, char, &str); 16] = [
    ("battery", icons::BATTERY_4, "Battery"),
    ("bluetooth", icons::BLUETOOTH, "Bluetooth"),
    ("brightness", icons::BRIGHTNESS_HIGH, "Brightness"),
    ("clipboard", icons::CLIPBOARD, "Clipboard"),
    ("clock", icons::CLOCK, "Clock"),
    ("control-center", icons::NOCTALIA, "Control Center"),
    ("launcher", icons::SEARCH, "Launcher"),
    ("media", icons::MUSIC, "Media"),
    ("network", icons::WIFI, "Network"),
    ("notifications", icons::BELL, "Notifications"),
    ("session", icons::SHUTDOWN, "Session"),
    ("system-monitor", icons::ACTIVITY, "System Monitor"),
    ("tray", icons::APPS, "Tray"),
    ("volume", icons::VOLUME_HIGH, "Volume"),
    ("wallpaper", icons::WALLPAPER_SELECTOR, "Wallpaper"),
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
        let mut s = String::from("# Écrit par la fenêtre de réglages d'Umbreon, avec les noms du settings.toml de Noctalia.\r\n");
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

// Tests run on several threads: they all see what is there at first, and nothing is shared.
#[cfg(test)]
pub fn on(s: S) -> bool {
    s.first() == Value::On(true)
}
#[cfg(test)]
pub fn num(s: S) -> f32 {
    if let Value::Num(v) = s.first() { v } else { 0.0 }
}
#[cfg(test)]
pub fn pick(s: S) -> usize {
    if let Value::Pick(v) = s.first() { v } else { 0 }
}
#[cfg(test)]
pub fn list(s: S) -> &'static [String] {
    if let Value::List(v) = s.first() { v.leak() } else { &[] }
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
