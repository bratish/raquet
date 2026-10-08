use crate::app::{App, HttpMethod, RequestHandler};
use crate::data::importers::{self, ImportBundle, ImportFormat};
use crate::models::CollectionItem;
use crate::utils::text::TextEdit;
use anyhow::{anyhow, Result};

#[derive(Debug, Clone, PartialEq)]
pub enum CommandMode {
    Visual,  // Visual mode (normal UI interaction)
    Command, // Command mode (: pressed after ESC)
}

#[derive(Debug, Clone)]
pub struct CommandState {
    pub mode: CommandMode,
    pub input: String,
    pub cursor: usize,
    pub history: Vec<String>,
    pub history_index: Option<usize>,
    pub escape_pressed: bool, // Track if ESC was pressed and ready for :
}

impl Default for CommandState {
    fn default() -> Self {
        Self {
            mode: CommandMode::Visual,
            input: String::new(),
            cursor: 0,
            history: Vec::new(),
            history_index: None,
            escape_pressed: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ImportTarget {
    Auto { path: String },
    Explicit { format: ImportFormat, path: String },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Get { url: String },
    Post { url: String },
    Put { url: String },
    Patch { url: String },
    Delete { url: String },
    Head { url: String },
    Options { url: String },
    Save { collection: String },
    Load { collection: String },
    Import { target: ImportTarget },
    ImportPostman { path: String },
    Header { key: String, value: String },
    RemoveHeader { key: String },
    Environment { name: String },
    History,
    Clear,
    Quit,
    Help,
}

pub struct CommandParser;

impl CommandParser {
    pub fn parse(input: &str) -> Result<Command> {
        let input = input.trim();
        if input.is_empty() {
            return Err(anyhow!("Empty command"));
        }

        let parts: Vec<&str> = input.splitn(2, ' ').collect();
        let command = parts[0].to_lowercase();
        let args = parts.get(1).unwrap_or(&"").trim();

        match command.as_str() {
            "get" | "g" => {
                if args.is_empty() {
                    return Err(anyhow!("GET command requires URL"));
                }
                Ok(Command::Get {
                    url: args.to_string(),
                })
            }
            "post" | "p" => {
                if args.is_empty() {
                    return Err(anyhow!("POST command requires URL"));
                }
                Ok(Command::Post {
                    url: args.to_string(),
                })
            }
            "put" => {
                if args.is_empty() {
                    return Err(anyhow!("PUT command requires URL"));
                }
                Ok(Command::Put {
                    url: args.to_string(),
                })
            }
            "patch" => {
                if args.is_empty() {
                    return Err(anyhow!("PATCH command requires URL"));
                }
                Ok(Command::Patch {
                    url: args.to_string(),
                })
            }
            "delete" | "del" | "d" => {
                if args.is_empty() {
                    return Err(anyhow!("DELETE command requires URL"));
                }
                Ok(Command::Delete {
                    url: args.to_string(),
                })
            }
            "head" | "options" => {
                if args.is_empty() {
                    return Err(anyhow!("{} command requires URL", command));
                }
                if command == "head" {
                    Ok(Command::Head {
                        url: args.to_string(),
                    })
                } else {
                    Ok(Command::Options {
                        url: args.to_string(),
                    })
                }
            }
            "save" | "s" => {
                if args.is_empty() {
                    return Err(anyhow!("Save command requires collection name"));
                }
                Ok(Command::Save {
                    collection: args.to_string(),
                })
            }
            "load" | "l" => {
                if args.is_empty() {
                    return Err(anyhow!("Load command requires collection name"));
                }
                Ok(Command::Load {
                    collection: args.to_string(),
                })
            }
            "importpostman" | "importpm" | "ipm" => {
                if args.is_empty() {
                    return Err(anyhow!("Import command requires file path"));
                }
                Ok(Command::ImportPostman {
                    path: args.to_string(),
                })
            }
            "import" | "imp" => {
                if args.is_empty() {
                    return Err(anyhow!("Import command requires path or format and path"));
                }

                let import_args: Vec<&str> = args.splitn(2, ' ').collect();
                match import_args[0].parse::<ImportFormat>() {
                    Ok(format) => {
                        let path = import_args
                            .get(1)
                            .map(|path| path.trim())
                            .filter(|path| !path.is_empty())
                            .ok_or_else(|| anyhow!("Import command requires path"))?;

                        Ok(Command::Import {
                            target: ImportTarget::Explicit {
                                format,
                                path: path.to_string(),
                            },
                        })
                    }
                    Err(_) => Ok(Command::Import {
                        target: ImportTarget::Auto {
                            path: args.to_string(),
                        },
                    }),
                }
            }
            "header" | "h" => {
                if args.is_empty() {
                    return Err(anyhow!("Header command requires key=value"));
                }
                if let Some(eq_pos) = args.find('=') {
                    let key = args[..eq_pos].trim().to_string();
                    let value = args[eq_pos + 1..].trim().to_string();
                    if key.is_empty() {
                        return Err(anyhow!("Header key cannot be empty"));
                    }
                    Ok(Command::Header { key, value })
                } else {
                    Err(anyhow!("Header command requires key=value format"))
                }
            }
            "removeheader" | "rmheader" | "rh" => {
                if args.is_empty() {
                    return Err(anyhow!("Remove header command requires header key"));
                }
                Ok(Command::RemoveHeader {
                    key: args.to_string(),
                })
            }
            "environment" | "env" | "e" => {
                if args.is_empty() {
                    return Err(anyhow!("Environment command requires environment name"));
                }
                Ok(Command::Environment {
                    name: args.to_string(),
                })
            }
            "history" | "hist" => Ok(Command::History),
            "clear" | "c" => Ok(Command::Clear),
            "quit" | "q" => Ok(Command::Quit),
            "help" | "?" => Ok(Command::Help),
            _ => Err(anyhow!("Unknown command: {}", command)),
        }
    }

    pub fn get_suggestions(input: &str) -> Vec<String> {
        let commands = vec![
            "get",
            "post",
            "put",
            "patch",
            "delete",
            "head",
            "options",
            "save",
            "load",
            "import",
            "header",
            "removeheader",
            "importpostman",
            "environment",
            "history",
            "clear",
            "quit",
            "help",
        ];

        if input.is_empty() {
            return commands.into_iter().map(|s| s.to_string()).collect();
        }

        let input_lower = input.to_lowercase();
        commands
            .into_iter()
            .filter(|cmd| cmd.starts_with(&input_lower))
            .map(|s| s.to_string())
            .collect()
    }

    pub fn get_help() -> Vec<String> {
        vec![
            "Available commands:".to_string(),
            "".to_string(),
            "HTTP Requests:".to_string(),
            "  get <url>     - Send GET request".to_string(),
            "  post <url>    - Send POST request".to_string(),
            "  put <url>     - Send PUT request".to_string(),
            "  patch <url>   - Send PATCH request".to_string(),
            "  delete <url>  - Send DELETE request".to_string(),
            "".to_string(),
            "  head <url>    - Send HEAD request".to_string(),
            "  options <url> - Send OPTIONS request".to_string(),
            "".to_string(),
            "Collections:".to_string(),
            "  save <name>   - Save current request to collection".to_string(),
            "  load <name>   - Load request from collection".to_string(),
            "  import [format] <path> - Import collection, auto-detecting format when omitted"
                .to_string(),
            "  importpostman <path> - Import Postman collection JSON file".to_string(),
            "".to_string(),
            "Headers:".to_string(),
            "  header <key>=<value>  - Add/update header".to_string(),
            "  removeheader <key>    - Remove header".to_string(),
            "".to_string(),
            "Other:".to_string(),
            "  environment <name>    - Switch environment".to_string(),
            "  history              - Show request history".to_string(),
            "  clear                - Clear current request".to_string(),
            "  quit                 - Exit application".to_string(),
            "  help                 - Show this help".to_string(),
            "".to_string(),
            "Shortcuts: g=get, p=post, d=delete, s=save, l=load, h=header, e=env, q=quit"
                .to_string(),
        ]
    }
}

pub struct CommandExecutor;

impl CommandExecutor {
    pub async fn execute(app: &mut App, command: Command) -> Result<String> {
        if app.is_loading
            && matches!(
                &command,
                Command::Get { .. }
                    | Command::Post { .. }
                    | Command::Put { .. }
                    | Command::Patch { .. }
                    | Command::Delete { .. }
                    | Command::Head { .. }
                    | Command::Options { .. }
            )
        {
            return Err(anyhow!("A request is already running"));
        }
        match command {
            Command::Get { url } => {
                app.url = url.clone();
                app.method = HttpMethod::GET;
                app.send_request_async();
                Ok(format!("GET request sent to {}", url))
            }
            Command::Post { url } => {
                app.url = url.clone();
                app.method = HttpMethod::POST;
                app.send_request_async();
                Ok(format!("POST request sent to {}", url))
            }
            Command::Put { url } => {
                app.url = url.clone();
                app.method = HttpMethod::PUT;
                app.send_request_async();
                Ok(format!("PUT request sent to {}", url))
            }
            Command::Patch { url } => {
                app.url = url.clone();
                app.method = HttpMethod::PATCH;
                app.send_request_async();
                Ok(format!("PATCH request sent to {}", url))
            }
            Command::Delete { url } => {
                app.url = url.clone();
                app.method = HttpMethod::DELETE;
                app.send_request_async();
                Ok(format!("DELETE request sent to {}", url))
            }
            Command::Head { url } => {
                app.url = url;
                app.method = HttpMethod::HEAD;
                app.send_request_async();
                Ok("HEAD request started".to_string())
            }
            Command::Options { url } => {
                app.url = url;
                app.method = HttpMethod::OPTIONS;
                app.send_request_async();
                Ok("OPTIONS request started".to_string())
            }
            Command::Save { collection } => {
                app.save_to_collection(&collection)?;
                Ok(format!("Request saved to collection '{}'", collection))
            }
            Command::Load { collection } => {
                let saved_request = app
                    .collection_manager
                    .get_collection(&collection)
                    .ok_or_else(|| anyhow!("Collection '{}' not found", collection))?
                    .requests
                    .iter()
                    .find_map(|item| match item {
                        CollectionItem::Request(request) => Some(request.clone()),
                        CollectionItem::Folder(_) => None,
                    })
                    .ok_or_else(|| anyhow!("Collection '{}' has no requests", collection))?;

                app.load_saved_request(&saved_request)?;

                Ok(format!(
                    "Loaded request '{}' from collection '{}'",
                    saved_request.name, collection
                ))
            }
            Command::ImportPostman { path } => {
                app.add_event(format!("Importing Postman collection from {}", path));
                let mut bundle = importers::import_bundle_from_file(
                    ImportFormat::Postman,
                    &importers::expand_path(&path)?,
                )?;
                let (environment_count, cookie_count) = persist_import_bundle(app, &mut bundle)?;
                let collection_name = bundle.collection.info.name.clone();
                app.focus_collection(&collection_name);
                let mut message = format!(
                    "Imported Postman collection '{}' from '{}'",
                    collection_name, path
                );
                if environment_count > 0 {
                    message.push_str(&format!(" with {} environment(s)", environment_count));
                }
                if cookie_count > 0 {
                    message.push_str(&format!(" and {} cookie(s)", cookie_count));
                }
                if !bundle.warnings.is_empty() {
                    message.push_str(&format!(" ({} warning(s))", bundle.warnings.len()));
                }
                app.add_event(format!("Imported collection '{}'", collection_name));
                record_import_warnings(app, &bundle);
                Ok(message)
            }
            Command::Import { target } => match target {
                ImportTarget::Explicit { format, path } => {
                    app.add_event(format!("Importing {} collection from {}", format, path));
                    let mut bundle = importers::import_bundle_from_file(
                        format,
                        &importers::expand_path(&path)?,
                    )?;
                    let (environment_count, cookie_count) =
                        persist_import_bundle(app, &mut bundle)?;
                    let collection_name = bundle.collection.info.name.clone();
                    app.focus_collection(&collection_name);
                    let mut message = format!(
                        "Imported {} collection '{}' from '{}'",
                        format, collection_name, path
                    );
                    if environment_count > 0 {
                        message.push_str(&format!(" with {} environment(s)", environment_count));
                    }
                    if cookie_count > 0 {
                        message.push_str(&format!(" and {} cookie(s)", cookie_count));
                    }
                    if !bundle.warnings.is_empty() {
                        message.push_str(&format!(" ({} warning(s))", bundle.warnings.len()));
                    }
                    app.add_event(format!("Imported collection '{}'", collection_name));
                    record_import_warnings(app, &bundle);
                    Ok(message)
                }
                ImportTarget::Auto { path } => {
                    app.add_event(format!("Detecting import format for {}", path));
                    let (format, mut bundle) =
                        importers::import_auto_bundle_from_file(&importers::expand_path(&path)?)?;
                    app.add_event(format!("Detected {} import", format));
                    let (environment_count, cookie_count) =
                        persist_import_bundle(app, &mut bundle)?;
                    let collection_name = bundle.collection.info.name.clone();
                    app.focus_collection(&collection_name);
                    let mut message = format!(
                        "Imported {} collection '{}' from '{}'",
                        format, collection_name, path
                    );
                    if environment_count > 0 {
                        message.push_str(&format!(" with {} environment(s)", environment_count));
                    }
                    if cookie_count > 0 {
                        message.push_str(&format!(" and {} cookie(s)", cookie_count));
                    }
                    if !bundle.warnings.is_empty() {
                        message.push_str(&format!(" ({} warning(s))", bundle.warnings.len()));
                    }
                    app.add_event(format!("Imported collection '{}'", collection_name));
                    record_import_warnings(app, &bundle);
                    Ok(message)
                }
            },
            Command::Header { key, value } => {
                app.headers
                    .retain(|existing, _| !existing.eq_ignore_ascii_case(&key));
                app.header_enabled
                    .retain(|existing, _| !existing.eq_ignore_ascii_case(&key));
                app.headers.insert(key.clone(), value.clone());
                app.header_enabled.insert(key.clone(), true);
                Ok(format!("Header '{}' set to '{}'", key, value))
            }
            Command::RemoveHeader { key } => {
                let key = app
                    .headers
                    .keys()
                    .find(|existing| existing.eq_ignore_ascii_case(&key))
                    .cloned()
                    .unwrap_or(key);
                if app.headers.remove(&key).is_some() {
                    app.header_enabled.remove(&key);
                    Ok(format!("Header '{}' removed", key))
                } else {
                    Err(anyhow!("Header '{}' not found", key))
                }
            }
            Command::Environment { name } => {
                let index = app
                    .environment_manager
                    .get_environments()
                    .iter()
                    .position(|environment| environment.name == name)
                    .ok_or_else(|| anyhow!("Environment '{}' not found", name))?;
                app.environment_manager.set_active_environment(index)?;
                Ok(format!("Switched to environment '{}'", name))
            }
            Command::History => {
                app.show_history = true;
                app.active_field = crate::app::Field::History;
                Ok("History panel opened".to_string())
            }
            Command::Clear => {
                app.url.clear();
                app.body.clear();
                app.body_kind = None;
                app.headers.clear();
                app.header_enabled.clear();
                app.exact_headers = false;
                app.require_resolved_variables = false;
                app.encode_url_parameters = false;
                app.response_display_text.clear();
                app.text_selection = None;
                app.selection_start = None;
                app.cursor_position = 0;
                app.response = None;
                app.response_metadata = None;
                app.response_cookies_detail_visible = false;
                app.cookie_dialog_visible = false;
                app.cookie_edit_value.clear();
                app.cookie_edit_cursor = 0;
                app.method = HttpMethod::GET;
                Ok("Request cleared".to_string())
            }
            Command::Quit => Ok("Quitting application".to_string()),
            Command::Help => {
                let help = CommandParser::get_help().join("\n");
                app.response_display_text.clear();
                app.text_selection = None;
                app.response = Some(help.clone());
                app.response_metadata = None;
                app.response_scroll = 0;
                Ok(help)
            }
        }
    }
}

fn persist_import_bundle(app: &mut App, bundle: &mut ImportBundle) -> Result<(usize, usize)> {
    for cookie in &bundle.cookies {
        RequestHandler::validate_cookie(&cookie.url, &cookie.cookie).map_err(anyhow::Error::msg)?;
    }
    let name = app
        .collection_manager
        .save_imported_collection(bundle.collection.clone())?;
    if let Err(error) = app
        .environment_manager
        .import_bundle_environments(&bundle.environments)
    {
        if let Err(rollback) = app.collection_manager.delete_collection(&name) {
            return Err(anyhow!("Environment import failed: {error:#}; collection rollback also failed: {rollback:#}. Review saved data before retrying."));
        }
        return Err(error);
    }
    bundle.collection.info.name = name;
    for cookie in &bundle.cookies {
        RequestHandler::upsert_cookie(&cookie.url, &cookie.cookie).map_err(anyhow::Error::msg)?;
    }
    app.add_event(format!(
        "Saved {} request item(s)",
        bundle.collection.requests.len()
    ));
    Ok((bundle.environments.len(), bundle.cookies.len()))
}

fn record_import_warnings(app: &mut App, bundle: &ImportBundle) {
    for warning in &bundle.warnings {
        app.add_event(format!("Import warning: {}", warning));
    }
}

impl CommandState {
    pub fn enter_command_mode(&mut self, prefill: Option<String>) {
        self.mode = CommandMode::Command;

        // Pre-fill with provided text if given
        if let Some(text) = prefill {
            self.input = text;
        }

        // Position cursor at the end of input
        self.cursor = self.input.chars().count();
        self.history_index = None;
    }

    pub fn exit_command_mode(&mut self) {
        self.mode = CommandMode::Visual;
        self.history_index = None;
        self.escape_pressed = false;
    }

    pub fn clear_command(&mut self) {
        self.input.clear();
        self.cursor = 0;
        self.history_index = None;
    }

    pub fn add_to_history(&mut self, command: String) {
        if !command.trim().is_empty() && self.history.last() != Some(&command) {
            self.history.push(command);
            if self.history.len() > 100 {
                self.history.remove(0);
            }
        }
    }

    pub fn navigate_history(&mut self, up: bool) {
        if self.history.is_empty() {
            return;
        }

        match self.history_index {
            None => {
                if up {
                    self.history_index = Some(self.history.len() - 1);
                    self.input = self.history[self.history.len() - 1].clone();
                    self.cursor = self.input.chars().count();
                }
            }
            Some(index) => {
                if up && index > 0 {
                    self.history_index = Some(index - 1);
                    self.input = self.history[index - 1].clone();
                    self.cursor = self.input.chars().count();
                } else if !up && index < self.history.len() - 1 {
                    self.history_index = Some(index + 1);
                    self.input = self.history[index + 1].clone();
                    self.cursor = self.input.chars().count();
                } else if !up {
                    self.history_index = None;
                    self.input.clear();
                    self.cursor = 0;
                }
            }
        }
    }

    pub fn insert_char(&mut self, c: char) {
        self.input.insert_char(self.cursor, c);
        self.cursor += 1;
        self.history_index = None;
    }

    pub fn delete_char(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.input.remove_char(self.cursor);
            self.history_index = None;
        }
    }

    pub fn move_cursor(&mut self, delta: isize) {
        let new_pos = (self.cursor as isize + delta).max(0) as usize;
        self.cursor = new_pos.min(self.input.chars().count());
    }

    pub fn clear_input(&mut self) {
        self.input.clear();
        self.cursor = 0;
        self.history_index = None;
    }

    pub fn handle_escape(&mut self) {
        self.escape_pressed = true;
    }

    pub fn clear_escape(&mut self) {
        self.escape_pressed = false;
    }

    pub fn is_ready_for_command(&self) -> bool {
        self.escape_pressed && self.mode == CommandMode::Visual
    }
}
