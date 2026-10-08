use super::command::CommandState;
use crate::data::history::ResponseData;
use crate::data::{AppConfig, CollectionManager, EnvironmentManager, History};
use crate::models::{CollectionItem, RequestBodyKind, ResponseMetadata, SavedRequest};
use crate::ui::ThemeManager;
use crossterm::event::KeyEvent;
use log::{debug, error};
use ratatui::style::Color;
use std::collections::{HashMap, VecDeque};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

const REQUEST_EVENT_LIMIT: usize = 50;

/// Response data sent from background request task
pub struct PendingResponse {
    pub record_history: bool,
    pub response_body: Option<String>,
    pub metadata: Option<ResponseMetadata>,
    pub request_url: String,
    pub request_method: HttpMethod,
    pub request_headers: HashMap<String, String>,
    pub request_body: Option<String>,
    pub response_data: Option<ResponseData>,
}

pub struct BatchRun {
    pub name: String,
    pub remaining: VecDeque<SavedRequest>,
    pub current: String,
    pub results: Vec<String>,
    pub succeeded: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputMode {
    Normal,
    Editing(Field),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Field {
    Url,         // 1. URL box (default)
    SendButton,  // 2. [Go] button
    SaveButton,  // 3. [+] button
    Headers,     // 4. Headers box
    RequestBody, // 5. Request body box
    ResponseHeaders,
    ResponseCookies,
    ResponseBody,
    Method,   // 6. Method box
    NavPanel, // 7. Left nav
    Collections,
    History,
    Environments,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NavigationContext {
    Main,         // Normal main interface
    Collections,  // Collections overlay
    History,      // History overlay
    Environments, // Environments overlay
}

impl Field {
    pub fn next(&self, context: NavigationContext) -> Self {
        match context {
            NavigationContext::Main => self.next_main(),
            NavigationContext::Collections => self.next_collections(),
            NavigationContext::History => self.next_history(),
            NavigationContext::Environments => self.next_environments(),
        }
    }

    pub fn previous(&self, context: NavigationContext) -> Self {
        match context {
            NavigationContext::Main => self.previous_main(),
            NavigationContext::Collections => self.previous_collections(),
            NavigationContext::History => self.previous_history(),
            NavigationContext::Environments => self.previous_environments(),
        }
    }

    fn next_main(&self) -> Self {
        match self {
            Field::Url => Field::SendButton,
            Field::SendButton => Field::SaveButton,
            Field::SaveButton => Field::Headers,
            Field::Headers => Field::RequestBody,
            Field::RequestBody => Field::ResponseHeaders,
            Field::ResponseHeaders => Field::ResponseCookies,
            Field::ResponseCookies => Field::ResponseBody,
            Field::ResponseBody => Field::Method,
            Field::Method => Field::NavPanel,
            Field::NavPanel => Field::Url,
            _ => Field::Url, // Fallback to main flow
        }
    }

    fn previous_main(&self) -> Self {
        match self {
            Field::Url => Field::NavPanel,
            Field::SendButton => Field::Url,
            Field::SaveButton => Field::SendButton,
            Field::Headers => Field::SaveButton,
            Field::RequestBody => Field::Headers,
            Field::ResponseHeaders => Field::RequestBody,
            Field::ResponseCookies => Field::ResponseHeaders,
            Field::ResponseBody => Field::ResponseCookies,
            Field::Method => Field::ResponseBody,
            Field::NavPanel => Field::Method,
            _ => Field::NavPanel, // Fallback to nav panel
        }
    }

    fn next_collections(&self) -> Self {
        Field::Collections // Stay in collections context
    }

    fn previous_collections(&self) -> Self {
        Field::Collections // Stay in collections context
    }

    fn next_history(&self) -> Self {
        Field::History // Stay in history context
    }

    fn previous_history(&self) -> Self {
        Field::History // Stay in history context
    }

    fn next_environments(&self) -> Self {
        Field::Environments // Stay in environments context
    }

    fn previous_environments(&self) -> Self {
        Field::Environments // Stay in environments context
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HttpMethod {
    GET,
    POST,
    PUT,
    DELETE,
    PATCH,
    HEAD,
    OPTIONS,
}

impl HttpMethod {
    pub fn as_str(&self) -> &'static str {
        match self {
            HttpMethod::GET => "GET",
            HttpMethod::POST => "POST",
            HttpMethod::PUT => "PUT",
            HttpMethod::DELETE => "DELETE",
            HttpMethod::PATCH => "PATCH",
            HttpMethod::HEAD => "HEAD",
            HttpMethod::OPTIONS => "OPTIONS",
        }
    }

    pub fn all() -> Vec<HttpMethod> {
        vec![
            HttpMethod::GET,
            HttpMethod::POST,
            HttpMethod::PUT,
            HttpMethod::DELETE,
            HttpMethod::PATCH,
            HttpMethod::HEAD,
            HttpMethod::OPTIONS,
        ]
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_uppercase().as_str() {
            "GET" => Some(HttpMethod::GET),
            "POST" => Some(HttpMethod::POST),
            "PUT" => Some(HttpMethod::PUT),
            "DELETE" => Some(HttpMethod::DELETE),
            "PATCH" => Some(HttpMethod::PATCH),
            "HEAD" => Some(HttpMethod::HEAD),
            "OPTIONS" => Some(HttpMethod::OPTIONS),
            _ => None,
        }
    }

    pub fn color(&self) -> Color {
        match self {
            HttpMethod::GET | HttpMethod::HEAD | HttpMethod::OPTIONS => Color::Green,
            HttpMethod::POST => Color::Cyan,
            HttpMethod::PUT => Color::Magenta,
            HttpMethod::PATCH => Color::Magenta,
            HttpMethod::DELETE => Color::Yellow,
        }
    }
}

impl Default for App {
    fn default() -> Self {
        Self::in_memory()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NavItem {
    Collections,
    Environments,
    History,
    Quit,
}

impl NavItem {
    pub fn all() -> Vec<NavItem> {
        vec![
            NavItem::Collections,
            NavItem::Environments,
            NavItem::History,
            NavItem::Quit,
        ]
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            NavItem::Collections => "Collections",
            NavItem::Environments => "Environments",
            NavItem::History => "History",
            NavItem::Quit => "Quit",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeaderEditState {
    Selecting,
    EditingKey,
    EditingValue,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CollectionView {
    List,
    Requests,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CollectionsFocus {
    List,
    NewButton,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CollectionEditState {
    Selecting,
    EditingName,
    EditingImportPath,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EnvironmentEditState {
    Selecting,
    EditingKey,
    EditingValue,
    EditingName,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EnvironmentsFocus {
    List,
    Variables,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HistoryDetailFocus {
    Cancel,
    Use,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CookieDialogFocus {
    Value,
    Save,
    Delete,
    Cancel,
}

impl CookieDialogFocus {
    pub fn next(self) -> Self {
        match self {
            CookieDialogFocus::Value => CookieDialogFocus::Save,
            CookieDialogFocus::Save => CookieDialogFocus::Delete,
            CookieDialogFocus::Delete => CookieDialogFocus::Cancel,
            CookieDialogFocus::Cancel => CookieDialogFocus::Value,
        }
    }

    pub fn previous(self) -> Self {
        match self {
            CookieDialogFocus::Value => CookieDialogFocus::Cancel,
            CookieDialogFocus::Save => CookieDialogFocus::Value,
            CookieDialogFocus::Delete => CookieDialogFocus::Save,
            CookieDialogFocus::Cancel => CookieDialogFocus::Delete,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectableRegion {
    Url,
    RequestBody,
    ResponseBody,
}

#[derive(Debug, Clone)]
pub struct TextSelection {
    pub region: SelectableRegion,
    pub start: usize,
    pub end: usize,
}

impl TextSelection {
    pub fn new(region: SelectableRegion, start: usize, end: usize) -> Self {
        let (start, end) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };
        Self { region, start, end }
    }

    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    pub fn contains(&self, position: usize) -> bool {
        position >= self.start && position <= self.end
    }

    pub fn update_end(&mut self, end: usize) {
        self.end = end;
        if self.start > self.end {
            std::mem::swap(&mut self.start, &mut self.end);
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct WidgetBounds {
    pub nav_items: [ratatui::layout::Rect; 4], // Collections, Environments, History, Quit
    pub method_box: ratatui::layout::Rect,
    pub url_box: ratatui::layout::Rect,
    pub go_button: ratatui::layout::Rect,
    pub add_button: ratatui::layout::Rect,
    pub headers_box: ratatui::layout::Rect,
    pub request_body_box: ratatui::layout::Rect,
    pub response_headers_box: ratatui::layout::Rect,
    pub response_cookies_box: ratatui::layout::Rect,
    pub response_body_box: ratatui::layout::Rect,
}

pub struct App {
    pub clipboard: super::clipboard::ClipboardService,
    // Core state
    pub url: String,
    pub method: HttpMethod,
    pub headers: HashMap<String, String>,
    pub body: String,
    pub body_kind: Option<RequestBodyKind>,
    pub input_mode: InputMode,
    pub active_field: Field,
    pub cursor_position: usize,

    // Response state
    pub response: Option<String>,
    pub response_metadata: Option<ResponseMetadata>,
    pub response_scroll: u16,
    pub response_headers_scroll: u16,
    pub response_cookies_scroll: u16,
    pub request_body_scroll: u16,
    pub response_cookies_selected_index: usize,
    pub response_cookies_detail_visible: bool,
    pub cookie_dialog_visible: bool,
    pub cookie_dialog_focus: CookieDialogFocus,
    pub cookie_edit_value: String,
    pub cookie_edit_cursor: usize,

    // UI state
    pub show_history: bool,
    pub history_selected_index: usize,
    pub history_detail_visible: bool,
    pub history_detail_focus: HistoryDetailFocus,
    pub show_method_selector: bool,
    pub maximized_panel: Option<Field>,
    pub selector_method_index: usize,
    pub nav_selected: NavItem,
    pub header_edit_state: HeaderEditState,
    pub selected_header_index: usize,
    pub header_edit_key: String,
    pub header_edit_value: String,
    pub header_enabled: HashMap<String, bool>,
    pub(crate) exact_headers: bool,
    pub(crate) require_resolved_variables: bool,
    pub(crate) encode_url_parameters: bool,
    pub headers_scroll: u16,

    // Data managers
    pub config: AppConfig,
    pub history: History,
    pub collection_manager: CollectionManager,

    // Collection state
    pub show_collections: bool,
    pub collections_focus: CollectionsFocus,
    pub show_collection_selector: bool,
    pub selector_collection_index: usize,
    pub collection_view: CollectionView,
    pub selected_collection: Option<String>,
    pub selected_request: Option<String>,
    pub collection_selected_index: usize,
    pub request_selected_index: usize,
    pub header_key_cursor: usize,
    pub header_value_cursor: usize,
    pub collection_edit_state: CollectionEditState,
    pub collection_edit_name: String,
    pub collection_name_cursor: usize,

    pub save_dialog_visible: bool,
    pub save_dialog_selected_index: usize,

    pub selection_start: Option<usize>,

    // Text selection state for mouse-based text selection
    pub text_selection: Option<TextSelection>,
    pub hovered_region: Option<SelectableRegion>, // For visual feedback on hover
    pub response_display_text: String,

    // Environment state
    pub environment_manager: EnvironmentManager,
    pub show_environments: bool,
    pub environment_selected_index: usize,
    pub environment_edit_state: EnvironmentEditState,
    pub environment_variable_selected_index: usize,
    pub environment_edit_key: String,
    pub environment_edit_value: String,
    pub environment_edit_name: String,
    pub environment_key_cursor: usize,
    pub environment_value_cursor: usize,
    pub environment_name_cursor: usize,

    pub environments_focus: EnvironmentsFocus,

    // Theme state
    pub theme_manager: ThemeManager,

    // Command line state
    pub command_state: CommandState,
    pub command_message: Option<String>,

    // Loading state
    pub is_loading: bool,
    pub loading_start_time: Option<std::time::Instant>,
    pub batch_run: Option<BatchRun>,

    // Widget bounds for mouse hit testing
    pub widget_bounds: WidgetBounds,

    // Events log for request tracking
    pub request_events: Vec<String>,

    // Channel for receiving responses from background tasks
    pub response_rx: UnboundedReceiver<PendingResponse>,
    pub response_tx: UnboundedSender<PendingResponse>,
}

impl App {
    pub fn get_navigation_context(&self) -> NavigationContext {
        if self.show_collections {
            NavigationContext::Collections
        } else if self.show_history {
            NavigationContext::History
        } else if self.show_environments {
            NavigationContext::Environments
        } else {
            NavigationContext::Main
        }
    }

    pub fn exit_overlay(&mut self) {
        self.show_collections = false;
        self.show_history = false;
        self.show_environments = false;
        self.active_field = Field::NavPanel;
    }

    pub fn add_event(&mut self, event: String) {
        self.request_events.push(event);
        // Keep recent activity bounded while preserving enough detail for debugging.
        if self.request_events.len() > REQUEST_EVENT_LIMIT {
            self.request_events.remove(0);
        }
    }

    pub fn clear_events(&mut self) {
        self.request_events.clear();
    }

    pub fn new() -> anyhow::Result<Self> {
        Self::load_from(&crate::data::storage::data_dir()?)
    }

    pub fn load_from(directory: &std::path::Path) -> anyhow::Result<Self> {
        let config = AppConfig::load_from(&directory.join("config.toml"))?;
        let history = History::load_from(directory.join("history.json"), config.app.history_size)?;
        let collections = CollectionManager::load_from(directory.join("collections.json"))?;
        let environments = EnvironmentManager::load_from(directory.join("environments.json"))?;
        Ok(Self::with_data(config, history, collections, environments))
    }

    /// An isolated session that never reads or writes saved user data.
    pub fn in_memory() -> Self {
        Self::with_data(
            AppConfig::default(),
            History::in_memory(100),
            CollectionManager::in_memory(),
            EnvironmentManager::in_memory(),
        )
    }

    fn with_data(
        config: AppConfig,
        history: History,
        collection_manager: CollectionManager,
        environment_manager: EnvironmentManager,
    ) -> Self {
        // Create channel for async responses
        let (response_tx, response_rx) = unbounded_channel();

        let mut app = Self {
            // Library/test sessions never access the real clipboard implicitly.
            // The interactive executable explicitly selects its backend.
            clipboard: super::clipboard::ClipboardService::new(
                super::clipboard::ClipboardMode::Off,
            ),
            url: config.app.default_url.clone(),
            config,
            method: HttpMethod::GET,
            headers: HashMap::new(),
            body: String::new(),
            body_kind: None,
            input_mode: InputMode::Normal,
            active_field: Field::Url,
            cursor_position: 0,
            response: None,
            response_metadata: None,
            response_scroll: 0,
            response_headers_scroll: 0,
            response_cookies_scroll: 0,
            request_body_scroll: 0,
            response_cookies_selected_index: 0,
            response_cookies_detail_visible: false,
            cookie_dialog_visible: false,
            cookie_dialog_focus: CookieDialogFocus::Value,
            cookie_edit_value: String::new(),
            cookie_edit_cursor: 0,
            show_history: false,
            history_selected_index: 0,
            history_detail_visible: false,
            history_detail_focus: HistoryDetailFocus::Cancel,
            show_method_selector: false,
            maximized_panel: None,
            selector_method_index: 0,
            nav_selected: NavItem::Collections,
            header_edit_state: HeaderEditState::Selecting,
            selected_header_index: 0,
            header_edit_key: String::new(),
            header_edit_value: String::new(),
            header_enabled: HashMap::new(),
            exact_headers: false,
            require_resolved_variables: false,
            encode_url_parameters: false,
            headers_scroll: 0,
            history,
            collection_manager,
            show_collections: false,
            collections_focus: CollectionsFocus::List,
            show_collection_selector: false,
            selector_collection_index: 0,
            collection_view: CollectionView::List,
            selected_collection: None,
            selected_request: None,
            collection_selected_index: 0,
            request_selected_index: 0,
            header_key_cursor: 0,
            header_value_cursor: 0,
            collection_edit_state: CollectionEditState::Selecting,
            collection_edit_name: String::new(),
            collection_name_cursor: 0,
            save_dialog_visible: false,
            save_dialog_selected_index: 0,
            selection_start: None,
            text_selection: None,
            hovered_region: None,
            response_display_text: String::new(),
            environment_manager,
            show_environments: false,
            environment_selected_index: 0,
            environment_edit_state: EnvironmentEditState::Selecting,
            environment_variable_selected_index: 0,
            environment_edit_key: String::new(),
            environment_edit_value: String::new(),
            environment_edit_name: String::new(),
            environment_key_cursor: 0,
            environment_value_cursor: 0,
            environment_name_cursor: 0,
            environments_focus: EnvironmentsFocus::List,
            theme_manager: ThemeManager::new(),
            command_state: CommandState::default(),
            command_message: None,
            is_loading: false,
            loading_start_time: None,
            batch_run: None,
            widget_bounds: WidgetBounds::default(),
            request_events: Vec::new(),
            response_rx,
            response_tx,
        };

        // Initialize headers from config
        for (key, value) in &app.config.app.default_headers {
            app.headers.insert(key.clone(), value.clone());
            app.header_enabled.insert(key.clone(), true);
        }

        // Initialize theme from config
        app.load_theme_from_config();

        app
    }

    fn load_theme_from_config(&mut self) {
        // Load custom themes from config
        for theme in self.config.theme.custom_themes.values() {
            self.theme_manager.add_theme(theme.clone());
        }

        // Set active theme from config
        if !self
            .theme_manager
            .set_active_theme(&self.config.theme.active_theme)
        {
            debug!(
                "Theme '{}' not found, using default",
                self.config.theme.active_theme
            );
        }

        // Update symbols based on nerd font setting
        if !self.config.theme.use_nerd_fonts {
            // Switch to ASCII symbols if nerd fonts are disabled
            if let Some(theme) = self
                .theme_manager
                .themes
                .get_mut(&self.theme_manager.active_theme)
            {
                theme.symbols = crate::ui::theme::SymbolScheme::ascii();
            }
        }
    }

    pub fn save_theme_config(&mut self) -> anyhow::Result<()> {
        // Update config with current theme settings
        self.config.theme.active_theme = self.theme_manager.active_theme.clone();

        // Save custom themes to config
        for (name, theme) in &self.theme_manager.themes {
            // Only save custom themes (not built-in ones)
            if !["Dark Modern", "Light Modern", "Classic"].contains(&name.as_str()) {
                self.config
                    .theme
                    .custom_themes
                    .insert(name.clone(), theme.clone());
            }
        }

        self.config.save()
    }

    pub fn get_ordered_headers(&self) -> Vec<(String, String)> {
        let mut headers: Vec<_> = self
            .headers
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        headers.sort_by(|a, b| a.0.cmp(&b.0));
        headers
    }

    pub fn apply_request_headers(&mut self, request_headers: HashMap<String, String>) {
        self.set_request_headers(request_headers, false);
    }

    pub(super) fn set_request_headers(
        &mut self,
        request_headers: HashMap<String, String>,
        exact: bool,
    ) {
        self.exact_headers = exact;
        let mut headers = if exact {
            HashMap::new()
        } else {
            self.config.app.default_headers.clone()
        };

        for (key, value) in request_headers {
            if let Some(existing_key) = headers
                .keys()
                .find(|existing_key| existing_key.eq_ignore_ascii_case(&key))
                .cloned()
            {
                headers.remove(&existing_key);
            }
            headers.insert(key, value);
        }

        self.headers = headers;
        self.header_enabled.clear();
        for key in self.headers.keys() {
            self.header_enabled.insert(key.clone(), true);
        }
    }

    pub fn load_saved_request(&mut self, saved: &SavedRequest) -> anyhow::Result<()> {
        let method = HttpMethod::parse(&saved.request.method)
            .ok_or_else(|| anyhow::anyhow!("Unsupported HTTP method: {}", saved.request.method))?;
        self.url = saved.request.url.clone();
        self.method = method;
        self.set_request_headers(saved.request.headers.clone(), saved.request.exact_headers);
        self.require_resolved_variables = saved.request.require_resolved_variables;
        self.encode_url_parameters = saved.request.encode_url_parameters;
        for disabled in &saved.request.disabled_headers {
            for (key, enabled) in &mut self.header_enabled {
                if key.eq_ignore_ascii_case(disabled) {
                    *enabled = false;
                }
            }
        }
        self.body = saved.request.body.clone().unwrap_or_default();
        self.body_kind = saved.request.body_kind.clone();
        self.cursor_position = 0;
        self.selection_start = None;
        self.text_selection = None;
        self.request_body_scroll = 0;
        Ok(())
    }

    pub fn get_ordered_collection_names(&self) -> Vec<String> {
        let mut names: Vec<_> = self
            .collection_manager
            .get_collections()
            .keys()
            .cloned()
            .collect();
        names.sort_by(|a, b| {
            let collections = self.collection_manager.get_collections();
            collections[b]
                .info
                .created_at
                .cmp(&collections[a].info.created_at)
                .then_with(|| a.cmp(b))
        });
        names
    }

    pub async fn handle_key(&mut self, key: KeyEvent) -> bool {
        crate::app::input::InputHandler::handle_key(self, key).await
    }

    pub fn handle_mouse(&mut self, mouse: crossterm::event::MouseEvent) -> bool {
        crate::app::input::InputHandler::handle_mouse(self, mouse)
    }

    pub fn send_request_async(&mut self) {
        crate::app::actions::RequestHandler::send_request_async(self)
    }

    /// Check for and process any pending responses from background tasks
    pub fn check_pending_responses(&mut self) {
        if let Ok(pending) = self.response_rx.try_recv() {
            let PendingResponse {
                record_history,
                response_body,
                metadata,
                request_url,
                request_method,
                request_headers,
                request_body,
                response_data,
            } = pending;

            // Clear loading state
            self.is_loading = false;
            self.loading_start_time = None;

            // Add completion event based on result
            if let Some(metadata) = &metadata {
                self.add_event("Response headers received".to_string());
                self.add_event(format!(
                    "Status: {} {}",
                    metadata.status, metadata.status_text
                ));
                self.add_event("Reading response body".to_string());
                self.add_event(format!("Completed in {}ms", metadata.time_ms));
                self.add_event(format!("Downloaded {} bytes", metadata.size_bytes));
            } else {
                self.add_event("Request failed".to_string());
            }

            if record_history {
                self.add_event("Saving history entry".to_string());
                if let Err(e) = self.history.add_entry(
                    request_url,
                    request_method,
                    request_headers,
                    request_body,
                    response_data,
                ) {
                    error!("Failed to save history: {:?}", e);
                    self.command_message = Some(format!(
                        "Request completed, but history was not saved: {e:#}"
                    ));
                    self.add_event("History save failed".to_string());
                }
            }

            // Update response fields
            self.response_scroll = 0;
            self.response_headers_scroll = 0;
            self.response_cookies_scroll = 0;
            self.text_selection = None;
            self.response_display_text.clear();
            self.response = response_body;
            self.response_metadata = metadata;
            self.response_cookies_selected_index = 0;
            self.response_cookies_detail_visible = false;
            self.cookie_dialog_visible = false;
            self.cookie_edit_value.clear();
            self.cookie_edit_cursor = 0;
            if let Some(batch) = &mut self.batch_run {
                if let Some(metadata) = &self.response_metadata {
                    if (200..400).contains(&metadata.status) {
                        batch.succeeded += 1;
                    }
                    batch.results.push(format!(
                        "[{}] {} ({}ms)",
                        metadata.status, batch.current, metadata.time_ms
                    ));
                } else {
                    batch.results.push(format!(
                        "[ERR] {}: {}",
                        batch.current,
                        self.response.as_deref().unwrap_or("Request failed")
                    ));
                }
                self.send_next_in_batch();
            }
        }
    }

    pub fn start_batch(&mut self, name: &str, requests: Vec<SavedRequest>) {
        if self.is_loading {
            self.command_message = Some("A request is already running".to_string());
            return;
        }
        if requests.is_empty() {
            self.command_message = Some(format!("No requests in {name}"));
            return;
        }
        self.clear_events();
        self.batch_run = Some(BatchRun {
            name: name.to_string(),
            total: requests.len(),
            remaining: requests.into(),
            current: String::new(),
            results: Vec::new(),
            succeeded: 0,
        });
        self.send_next_in_batch();
    }

    fn send_next_in_batch(&mut self) {
        let Some(batch) = &mut self.batch_run else {
            return;
        };
        if let Some(saved) = batch.remaining.pop_front() {
            batch.current = saved.name.clone();
            if let Err(error) = self.load_saved_request(&saved) {
                if let Some(batch) = &mut self.batch_run {
                    batch.results.push(format!("[ERR] {}: {error}", saved.name));
                }
                self.send_next_in_batch();
                return;
            }
            self.send_request_async();
        } else {
            let batch = self.batch_run.take().unwrap();
            self.response = Some(format!(
                "Batch: {}\nTotal: {} | Success: {} | Failed: {}\n\n{}",
                batch.name,
                batch.total,
                batch.succeeded,
                batch.total - batch.succeeded,
                batch.results.join("\n")
            ));
            self.response_metadata = None;
            self.response_display_text.clear();
            self.add_event(format!(
                "Completed {}: {}/{} succeeded",
                batch.name, batch.succeeded, batch.total
            ));
        }
    }

    pub fn is_request_in_collection(&self) -> bool {
        if let Some(collection_name) = &self.selected_collection {
            if let Some(collection) = self.collection_manager.get_collection(collection_name) {
                for item in &collection.requests {
                    if let CollectionItem::Request(req) = item {
                        if req.request.method == self.method.as_str() && req.request.url == self.url
                        {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    pub fn save_to_collection(&mut self, collection_name: &str) -> anyhow::Result<()> {
        self.collection_manager.save_request(
            collection_name,
            SavedRequest {
                name: format!("{} {}", self.method.as_str(), self.url),
                request: crate::models::collection::Request {
                    require_resolved_variables: self.require_resolved_variables,
                    encode_url_parameters: self.encode_url_parameters,
                    exact_headers: self.exact_headers,
                    folder_run_rank: None,
                    method: self.method.as_str().to_string(),
                    url: self.url.clone(),
                    headers: self.headers.clone(),
                    disabled_headers: self
                        .header_enabled
                        .iter()
                        .filter_map(|(key, enabled)| (!enabled).then_some(key.clone()))
                        .collect(),
                    body: (!self.body.is_empty()).then(|| self.body.clone()),
                    body_kind: self.body_kind.clone(),
                },
            },
        )
    }

    pub fn focus_collection(&mut self, collection_name: &str) {
        self.show_collections = true;
        self.show_history = false;
        self.show_environments = false;
        self.collection_view = CollectionView::List;
        self.active_field = Field::Collections;
        self.selected_collection = Some(collection_name.to_string());
        self.request_selected_index = 0;

        if let Some(index) = self
            .get_ordered_collection_names()
            .iter()
            .enumerate()
            .find_map(|(index, name)| (name == collection_name).then_some(index))
        {
            self.collection_selected_index = index;
        }
    }

    pub fn update_request_body(&mut self, new_body: String) {
        self.body = new_body;
        self.body_kind = None;
        // Update Content-Length when body changes
        self.headers
            .insert("Content-Length".to_string(), self.body.len().to_string());
    }

    pub fn get_ordered_environment_variables(&self, env_index: usize) -> Vec<(String, String)> {
        if let Some(env) = self.environment_manager.get_environment(env_index) {
            let mut vars: Vec<_> = env
                .variables
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            vars.sort_by(|a, b| a.0.cmp(&b.0));
            vars
        } else {
            Vec::new()
        }
    }

    /// Derive the command representation of current visual state
    /// Returns the command that would produce the current request
    pub fn derive_command(&self) -> String {
        // Start with method
        let method = self.method.as_str().to_lowercase();

        // Add URL if present
        if !self.url.is_empty() {
            format!("{} {}", method, self.url)
        } else {
            method
        }
    }

    /// Get the text to display in the status bar
    /// Always shows field-specific controls (status bar is separate from command line now)
    pub fn get_status_bar_text(&self) -> String {
        // Show field-specific controls based on active field and overlays
        if self.show_collections {
            String::from("Collections: [↑↓] Navigate | [Enter] Select/Load | [r] Run Req | [f] Run Folder | [R] Run All | [N] New | [I] Import | [Del] Delete | [Esc] Close")
        } else if self.show_history {
            String::from("History: [↑↓] Navigate | [Enter] Details | [Del] Delete | [Esc] Close")
        } else if self.show_environments {
            String::from("Environments: [↑↓] Navigate | [Enter] Edit | [N] New Var | [Del] Delete | [Esc] Close | [Tab] Switch")
        } else if self.save_dialog_visible {
            String::from("Save: [↑↓] Select Collection | [Enter] Save | [Esc] Cancel")
        } else if self.cookie_dialog_visible {
            String::from(
                "Cookie: [Tab/←→] Focus | [Enter] Save/Act | [Esc] Close | Edit in Value field",
            )
        } else if self.show_method_selector {
            String::from("Method: [↑↓] Select | [Enter] Confirm | [Esc] Cancel")
        } else {
            // Main interface - show controls for active field
            match self.active_field {
                        Field::Url => {
                            if self.input_mode == InputMode::Editing(Field::Url) {
                                String::from("URL: [Enter/Esc] Done | [Ctrl+C] Copy Selection")
                            } else {
                                String::from("URL: [Enter] Edit | [C] Copy | [G] Send | [:] Command Mode | [Tab] Navigate")
                            }
                        }
                        Field::SendButton => String::from("Go: [Enter]/[G] Send Request | [Tab] Navigate | [:] Command Mode"),
                        Field::SaveButton => String::from("Add: [Enter]/[A] Add to Collection | [Tab] Navigate | [:] Command Mode"),
                        Field::Headers => {
                            if self.header_edit_state == HeaderEditState::Selecting {
                                String::from("Headers: [↑↓] Navigate | [Enter] Edit | [Space] Toggle | [N] New | [Del] Delete | [C] Copy | [M] Maximize | [Tab] Navigate")
                            } else {
                                String::from("Headers: [Enter] Confirm | [Esc] Cancel | [Tab] Next Field")
                            }
                        }
                        Field::RequestBody => {
                            if self.input_mode == InputMode::Editing(Field::RequestBody) {
                                String::from("Request Body: [Esc] Done | [Ctrl+C] Copy Selection | Type to edit")
                            } else {
                                String::from("Request Body: [↑↓] Scroll | [Enter] Edit | [C] Copy | [M] Maximize | [Tab] Navigate | [:] Command Mode")
                            }
                        }
                        Field::Method => {
                            String::from("Method: [Enter]/[↑↓] Select | [C] Copy | [Tab] Navigate | [:] Command Mode")
                        }
                        Field::NavPanel => {
                            String::from("Navigation: [↑↓] Select | [Enter] Open | [C] Collections | [E] Environments | [Y] History | [Q] Quit")
                        }
                        Field::ResponseCookies => {
                            String::from("Cookies: [↑↓] Navigate | [Enter] Details | [C] Copy | [M] Maximize | [Esc] Close")
                        }
                        Field::ResponseHeaders => {
                            String::from("Response Headers: [↑↓] Scroll | [C] Copy | [M] Maximize | [Tab] Navigate")
                        }
                        Field::ResponseBody => {
                            String::from("Response Body: [↑↓] Scroll | [C] Copy | [M] Maximize | [Tab] Navigate")
                        }
                        _ => {
                            // Fallback to showing current command
                            let cmd = self.derive_command();
                            if self.url.is_empty() {
                                String::from("[:] for command mode | [Tab] to navigate")
                            } else {
                                format!(":{} | [Tab] Navigate | [:] Command Mode", cmd)
                            }
                        }
                    }
        }
    }

    /// Sync visual state from command input (real-time bidirectional sync)
    /// Parses the current command input and updates URL and method accordingly
    /// Only syncs for HTTP method commands (get, post, put, patch, delete)
    pub fn sync_visual_from_command(&mut self) {
        let input = self.command_state.input.trim();
        if input.is_empty() {
            return;
        }

        // Parse command to extract method and URL
        let parts: Vec<&str> = input.splitn(2, ' ').collect();
        if parts.len() < 2 || parts[1].trim().is_empty() {
            return;
        }

        let command = parts[0].to_lowercase();

        // Try to parse method from command
        let method = match command.as_str() {
            "get" | "g" => Some(HttpMethod::GET),
            "post" | "p" => Some(HttpMethod::POST),
            "put" => Some(HttpMethod::PUT),
            "patch" => Some(HttpMethod::PATCH),
            "delete" | "del" | "d" => Some(HttpMethod::DELETE),
            "head" => Some(HttpMethod::HEAD),
            "options" => Some(HttpMethod::OPTIONS),
            _ => None,
        };

        // Only update visual state if this is an HTTP method command
        if let Some(m) = method {
            self.method = m;

            // Update URL if present (second part of command)
            if parts.len() > 1 {
                let url = parts[1].trim();
                if !url.is_empty() {
                    self.url = url.to_string();
                } else {
                    self.url.clear();
                }
            } else {
                // If only method is specified, clear URL
                self.url.clear();
            }
        }
        // If not an HTTP method command (e.g., "header", "save", etc.),
        // don't modify visual state - these commands have different purposes
    }
}

#[cfg(test)]
mod event_tests {
    use super::{App, REQUEST_EVENT_LIMIT};

    #[test]
    fn event_log_keeps_recent_entries_only() {
        let mut app = App::in_memory();

        for index in 0..REQUEST_EVENT_LIMIT + 5 {
            app.add_event(format!("event {}", index));
        }

        assert_eq!(app.request_events.len(), REQUEST_EVENT_LIMIT);
        assert_eq!(app.request_events.first().unwrap(), "event 5");
        assert_eq!(
            app.request_events.last().unwrap(),
            &format!("event {}", REQUEST_EVENT_LIMIT + 4)
        );
    }
}
