use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinnedApp {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub custom_title: Option<String>,
    pub url: String,
    pub icon: String,
    #[serde(default)]
    pub session_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color: String,
    #[serde(default)]
    pub is_ephemeral: bool,
    #[serde(default)]
    pub pinned_apps: Vec<PinnedApp>,
    #[serde(default = "default_true")]
    pub blocker_enabled: bool,
    #[serde(default)]
    pub pin_hash: Option<String>,
    #[serde(default)]
    pub emails: Vec<String>,
    #[serde(default)]
    pub dns_provider: String,
    #[serde(default)]
    pub last_opened_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabInfo {
    pub id: String,
    pub profile_id: String,
    #[serde(default)]
    pub session_id: String,
    pub title: String,
    pub url: String,
    pub favicon: String,
    #[serde(default)]
    pub is_loading: bool,
    #[serde(default)]
    pub is_sleeping: bool,
    #[serde(default)]
    pub is_isolated: bool,
    #[serde(default)]
    pub is_pinned: bool,
    #[serde(default)]
    pub is_playing_audio: bool,
    #[serde(default)]
    pub is_muted: bool,
    #[serde(default)]
    pub group_name: String,
    #[serde(default)]
    pub group_color: String,
    #[serde(default)]
    pub custom_title: Option<String>,
    #[serde(default = "default_zoom")]
    pub zoom_level: f64,
    pub last_active_at: i64,
    pub created_at: String,
}

fn default_zoom() -> f64 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PasswordEntry {
    pub id: String,
    pub profile_id: String,
    pub domain: String,
    pub url: String,
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: String,
    pub profile_id: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub favicon: String,
    #[serde(default)]
    pub thumbnail: String,
    #[serde(default)]
    pub folder: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryItem {
    pub id: String,
    pub profile_id: String,
    pub title: String,
    pub url: String,
    pub visited_at: String,
    #[serde(default = "default_visit_count")]
    pub visit_count: u32,
}

fn default_visit_count() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserSettings {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_tab_layout")]
    pub tab_layout: String,
    #[serde(default = "default_search_engine")]
    pub search_engine: String,
    #[serde(default = "default_true")]
    pub adblock_enabled: bool,
    #[serde(default = "default_adblock_level")]
    pub adblock_level: u8,
    #[serde(default)]
    pub ntp_wallpaper: String,
    #[serde(default = "default_true")]
    pub auto_pip: bool,
    #[serde(default = "default_auto_sleep")]
    pub auto_sleep_minutes: u32,
    #[serde(default = "default_max_active_tabs")]
    pub max_active_tabs: u32,
    #[serde(default = "default_max_active_profiles")]
    pub max_active_profiles: u32,
    #[serde(default = "default_true")]
    pub sleep_other_profiles_on_switch: bool,
    #[serde(default)]
    pub sidebar_collapsed: bool,
    #[serde(default)]
    pub sidebar_floating: bool,
    #[serde(default)]
    pub profile_rail_autohide: bool,
    #[serde(default = "default_floating_opacity")]
    pub floating_opacity: u32,
    #[serde(default = "default_true")]
    pub show_bookmarks_bar: bool,
    #[serde(default)]
    pub disable_cache: bool,
    #[serde(default = "default_true")]
    pub restore_session: bool,
    #[serde(default = "default_true")]
    pub ask_save_password: bool,
    #[serde(default)]
    pub isolate_per_tab: bool,
    #[serde(default)]
    pub dnt_enabled: bool,
    #[serde(default = "default_region")]
    pub region: String,
    #[serde(default = "default_homepage")]
    pub homepage: String,
    #[serde(default = "default_zoom")]
    pub default_zoom: f64,
    #[serde(default)]
    pub clear_history_on_exit: bool,
    #[serde(default)]
    pub proxy_server: String,
    #[serde(default)]
    pub vpn_adapter: String,
    #[serde(default)]
    pub lan_device_name: String,
    #[serde(default)]
    pub lan_pin: String,
    #[serde(default)]
    pub vault_passcode_hash: Option<String>,
    #[serde(default = "default_true")]
    pub floating_video_grab: bool,
}

fn default_theme() -> String {
    "dark".to_string()
}
fn default_tab_layout() -> String {
    "vertical".to_string()
}
fn default_search_engine() -> String {
    "google".to_string()
}
fn default_true() -> bool {
    true
}
fn default_auto_sleep() -> u32 {
    10
}
fn default_max_active_tabs() -> u32 {
    5
}
fn default_max_active_profiles() -> u32 {
    2
}
fn default_region() -> String {
    "auto".to_string()
}
fn default_homepage() -> String {
    "phy://newtab".to_string()
}
fn default_adblock_level() -> u8 {
    1
}
fn default_floating_opacity() -> u32 {
    92
}

impl Default for BrowserSettings {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            tab_layout: default_tab_layout(),
            search_engine: default_search_engine(),
            adblock_enabled: true,
            adblock_level: default_adblock_level(),
            ntp_wallpaper: String::new(),
            auto_pip: true,
            auto_sleep_minutes: 10,
            max_active_tabs: 5,
            max_active_profiles: 2,
            sleep_other_profiles_on_switch: true,
            sidebar_collapsed: false,
            sidebar_floating: false,
            profile_rail_autohide: false,
            floating_opacity: default_floating_opacity(),
            show_bookmarks_bar: true,
            disable_cache: false,
            restore_session: true,
            ask_save_password: true,
            isolate_per_tab: false,
            dnt_enabled: true,
            region: default_region(),
            homepage: default_homepage(),
            default_zoom: default_zoom(),
            clear_history_on_exit: false,
            proxy_server: String::new(),
            vpn_adapter: String::new(),
            lan_device_name: String::new(),
            lan_pin: String::new(),
            vault_passcode_hash: None,
            floating_video_grab: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalNote {
    pub id: String,
    pub title: String,
    pub content: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub profile_id: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FavoriteBook {
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub favicon: String,
    #[serde(default)]
    pub thumbnail: String,
    #[serde(default)]
    pub profile_id: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalWebPanel {
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub icon: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedState {
    #[serde(default)]
    pub profiles: Vec<Profile>,
    #[serde(default)]
    pub tabs: Vec<TabInfo>,
    #[serde(default)]
    pub active_profile_id: String,
    #[serde(default)]
    pub active_tab_id: Option<String>,
    #[serde(default)]
    pub bookmarks: Vec<Bookmark>,
    #[serde(default)]
    pub history: Vec<HistoryItem>,
    #[serde(default)]
    pub notes: Vec<GlobalNote>,
    #[serde(default)]
    pub favorite_books: Vec<FavoriteBook>,
    #[serde(default)]
    pub web_panels: Vec<GlobalWebPanel>,
    #[serde(default)]
    pub settings: BrowserSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingPasswordPrompt {
    pub tab_id: String,
    pub profile_id: String,
    pub domain: String,
    pub url: String,
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutCutout {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub sharp: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewportLayout {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub vw: f64,
    #[serde(default)]
    pub vh: f64,
    #[serde(default)]
    pub cutouts: Vec<LayoutCutout>,
    #[serde(default)]
    pub panel_rect: Option<LayoutCutout>,
    pub content_visible: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum ShellCommand {
    Init,
    UpdateLayout {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        #[serde(default)]
        vw: f64,
        #[serde(default)]
        vh: f64,
        #[serde(default)]
        cutouts: Vec<LayoutCutout>,
        #[serde(default)]
        panel_rect: Option<LayoutCutout>,
        content_visible: bool,
    },
    // Profiles
    SwitchProfile {
        profile_id: String,
    },
    UnlockProfile {
        profile_id: String,
        pin: String,
    },
    CreateProfile {
        name: String,
        icon: String,
        color: String,
        #[serde(default)]
        pin: Option<String>,
        #[serde(default)]
        emails: Vec<String>,
        #[serde(default)]
        dns_provider: String,
    },
    UpdateProfile {
        profile_id: String,
        name: String,
        icon: String,
        color: String,
        #[serde(default)]
        pin: Option<String>,
        #[serde(default)]
        clear_pin: bool,
        #[serde(default)]
        emails: Vec<String>,
        #[serde(default)]
        dns_provider: String,
    },
    DeleteProfile {
        profile_id: String,
    },
    ReorderProfiles {
        profile_ids: Vec<String>,
    },
    ShowProfileMenu {
        profile_id: String,
    },
    ClearProfileData {
        profile_id: String,
    },
    AddPinnedApp {
        profile_id: String,
        title: String,
        url: String,
        icon: String,
    },
    RemovePinnedApp {
        profile_id: String,
        app_id: String,
    },
    RenamePinnedApp {
        profile_id: String,
        app_id: String,
        title: String,
    },
    // Tabs
    NewTab {
        profile_id: Option<String>,
        url: Option<String>,
        isolated: Option<bool>,
        session_id: Option<String>,
    },
    ActivateTab {
        tab_id: String,
    },
    CloseTab {
        tab_id: String,
    },
    TogglePinTab {
        tab_id: String,
    },
    ReorderTabs {
        tab_ids: Vec<String>,
    },
    ShowTabMenu {
        tab_id: String,
    },
    SleepTab {
        tab_id: String,
    },
    SleepInactiveTabs,
    Navigate {
        tab_id: Option<String>,
        input: String,
    },
    GoBack,
    GoForward,
    Reload,
    Zoom {
        delta: f64,
        reset: Option<bool>,
    },
    ToggleDevtools,
    TogglePip,
    // Bookmarks
    ToggleBookmark {
        title: String,
        url: String,
        profile_id: String,
        #[serde(default)]
        favicon: String,
        #[serde(default)]
        folder: Option<String>,
    },
    UpdateBookmark {
        bookmark_id: String,
        title: String,
        url: String,
        #[serde(default)]
        folder: Option<String>,
    },
    DeleteBookmark {
        bookmark_id: String,
    },
    SaveNote {
        id: Option<String>,
        title: String,
        content: String,
        #[serde(default)]
        tags: Vec<String>,
        #[serde(default)]
        color: String,
        #[serde(default)]
        profile_id: String,
        pinned: Option<bool>,
    },
    DeleteNote {
        note_id: String,
    },
    TogglePinNote {
        note_id: String,
    },
    SaveFavoriteBook {
        id: Option<String>,
        title: String,
        url: String,
        #[serde(default)]
        artist: String,
        #[serde(default)]
        tags: Vec<String>,
        #[serde(default)]
        notes: String,
        #[serde(default)]
        favicon: String,
        #[serde(default)]
        thumbnail: String,
        #[serde(default)]
        profile_id: String,
        pinned: Option<bool>,
    },
    DeleteFavoriteBook {
        fav_id: String,
    },
    CaptureTabThumbnail {
        tab_id: Option<String>,
    },
    TogglePinFavoriteBook {
        fav_id: String,
    },
    ReorderBookmark {
        bookmark_id: String,
        target_bookmark_id: String,
        insert_after: bool,
    },
    ShowBookmarkMenu {
        bookmark_id: String,
    },
    // History
    DeleteHistoryItem {
        history_id: String,
    },
    ClearHistory,
    RequestHistory,
    RequestFavoriteBooks,
    RequestBookmarks,
    ToggleMuteTab {
        tab_id: String,
    },
    ExportBackup,
    ImportBackup,
    FindInPage {
        query: String,
        forward: bool,
        clear: bool,
    },
    ImportBookmarksHtml {
        profile_id: String,
    },
    ScanBrowserProfiles,
    ImportFromBrowser {
        source_path: String,
        import_bookmarks: bool,
        import_history: bool,
    },
    ImportPasswordsCsv,
    SetTabGroup {
        tab_id: String,
        group_name: String,
        group_color: String,
    },
    TriggerPhyDmGrab,
    // Standalone Downloads
    ListDownloads,
    PauseDownload {
        download_id: String,
    },
    ResumeDownload {
        download_id: String,
    },
    StopDownload {
        download_id: String,
    },
    DeleteDownload {
        download_id: String,
    },
    OpenDownloadFile {
        download_id: String,
    },
    OpenDownloadFolder {
        #[serde(default)]
        download_id: String,
    },
    ClearFinishedDownloads,
    // Passwords
    SavePassword {
        id: Option<String>,
        profile_id: String,
        domain: String,
        url: String,
        username: String,
        password: String,
        notes: Option<String>,
    },
    DeletePassword {
        password_id: String,
    },
    AutofillPassword {
        password_id: String,
    },
    GeneratePassword {
        length: Option<usize>,
    },
    DismissPasswordPrompt,
    SetVaultPasscode {
        #[serde(default)]
        current_passcode: Option<String>,
        #[serde(default)]
        new_passcode: Option<String>,
        #[serde(default)]
        clear: bool,
    },
    UnlockVault {
        passcode: String,
    },
    // Settings
    UpdateSettings {
        settings: BrowserSettings,
    },
    ToggleDisableCache {
        enabled: bool,
    },
    // Window controls (if needed)
    OpenExternalUrl {
        url: String,
    },
    ListNetworkAdapters,
    SetVpnAdapterMetric {
        adapter_name: String,
    },
    ResetVpnAdapterMetric {
        adapter_name: String,
    },
    // LAN Share (Notes, Images, Videos, Files)
    LanRefreshPeers,
    LanAddManualPeer {
        ip: String,
        port: Option<u16>,
        name: Option<String>,
    },
    LanSendNote {
        target_ip: String,
        target_port: u16,
        target_name: String,
        text: String,
    },
    LanPickAndSendFile {
        target_ip: String,
        target_port: u16,
        target_name: String,
    },
    LanSendBytes {
        target_ip: String,
        target_port: u16,
        target_name: String,
        filename: String,
        data_b64: String,
    },
    LanOpenPath {
        path: String,
    },
    LanDeleteItem {
        item_id: String,
    },
    LanClearItems,
    // Extensions & Userscripts
    ExtPickUnpacked,
    ExtAddUserscript {
        name: String,
        matches: String,
        custom_js: String,
        custom_css: String,
    },
    ExtToggle {
        ext_id: String,
    },
    ExtReload {
        ext_id: String,
    },
    ExtRemove {
        ext_id: String,
    },
    ExtOpenPopup {
        ext_id: String,
    },
    // Native Tab Blocker (integrated from extention-bloker)
    BlockerToggleEnabled,
    BlockerToggleProfile {
        profile_id: String,
    },
    BlockerSetDefaultMode {
        mode: String,
    },
    BlockerBlockUrl {
        url: String,
        mode: String,
        close_tab_id: Option<String>,
    },
    BlockerAllowUrl {
        url: String,
    },
    BlockerAddKeyword {
        keyword: String,
    },
    BlockerRemoveEntry {
        list_type: String,
        value: String,
        mode: Option<String>,
    },
    BlockerDismissPending {
        url: String,
    },
    BlockerClearPending,
    BlockerBlockActiveTab,
    LogJsError {
        message: String,
        #[serde(default)]
        source: Option<String>,
        #[serde(default)]
        line: Option<u32>,
    },
    OpenLogFile,
    RenameTab {
        tab_id: String,
        title: String,
    },
    SetContentBlur {
        blurred: bool,
    },
    SaveWebPanel {
        id: Option<String>,
        title: String,
        url: String,
        #[serde(default)]
        icon: String,
    },
    DeleteWebPanel {
        panel_id: String,
    },
    OpenWebPanel {
        panel_id: String,
    },
    CloseWebPanel,
    ReloadWebPanel,
    OpenWebPanelInTab,
    ShowFloatingPanel {
        kind: String,
        x: f64,
        y: f64,
        #[serde(default)]
        align_right: bool,
        #[serde(default)]
        payload: serde_json::Value,
    },
    HideFloatingPanel {
        #[serde(default)]
        kind: Option<String>,
    },
    UpdateFloatingPanel {
        kind: String,
        #[serde(default)]
        payload: serde_json::Value,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledExtension {
    pub id: String,
    pub kind: String, // "unpacked" | "userscript"
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub folder_path: String,
    #[serde(default)]
    pub popup_path: String,
    #[serde(default)]
    pub matches: String,
    #[serde(default)]
    pub custom_js: String,
    #[serde(default)]
    pub custom_css: String,
    #[serde(default)]
    pub script_count: usize,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanPeer {
    pub id: String,
    pub name: String,
    pub ip: String,
    pub tcp_port: u16,
    #[serde(default)]
    pub is_manual: bool,
    pub last_seen: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanItem {
    pub id: String,
    pub direction: String, // "in" | "out"
    pub kind: String,      // "note" | "image" | "video" | "file"
    pub peer_name: String,
    pub peer_ip: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub file_path: String,
    #[serde(default)]
    pub size_bytes: u64,
    pub created_at: String,
}
