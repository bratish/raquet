use ratatui::style::{Color, Modifier, Style};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub name: String,
    pub colors: ColorScheme,
    pub styles: StyleScheme,
    pub symbols: SymbolScheme,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorScheme {
    // Primary colors
    pub primary: String,    // Main accent color
    pub secondary: String,  // Secondary accent
    pub background: String, // Main background
    pub surface: String,    // Card/panel background

    // UI element colors
    pub text_primary: String,   // Main text
    pub text_secondary: String, // Secondary text
    pub text_muted: String,     // Disabled/muted text

    // Status colors
    pub success: String, // Success states (2xx HTTP)
    pub warning: String, // Warning states (3xx HTTP)
    pub error: String,   // Error states (4xx/5xx HTTP)
    pub info: String,    // Info states

    // Interactive colors
    pub focus: String,     // Focused elements
    pub selection: String, // Selected elements
    pub hover: String,     // Hover states

    // HTTP method colors
    pub method_get: String,
    pub method_post: String,
    pub method_put: String,
    pub method_patch: String,
    pub method_delete: String,

    // Border colors
    pub border_normal: String,
    pub border_focus: String,
    pub border_accent: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StyleScheme {
    pub use_bold: bool,
    pub use_italic: bool,
    pub use_underline: bool,
    pub border_style: BorderStyle,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum BorderStyle {
    Rounded,
    Sharp,
    Double,
    Thick,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SymbolScheme {
    // Navigation symbols
    pub arrow_right: String, // ▶ or >
    pub arrow_left: String,  // ◀ or <
    pub arrow_up: String,    // ▲ or ^
    pub arrow_down: String,  // ▼ or v

    // Status symbols
    pub success: String, // ✓ or [OK]
    pub error: String,   // ✗ or [ERR]
    pub warning: String, // ⚠ or [WARN]
    pub info: String,    // ℹ or [INFO]

    // Powerline symbols (optional, fallback to basic)
    pub powerline_right: String,      //  or >
    pub powerline_left: String,       //  or <
    pub powerline_right_thin: String, //  or |
    pub powerline_left_thin: String,  //  or |

    // UI symbols
    pub checkbox_checked: String,   // ☑ or [x]
    pub checkbox_unchecked: String, // ☐ or [ ]
    pub radio_selected: String,     // ● or (*)
    pub radio_unselected: String,   // ○ or ( )

    // Connection symbols
    pub connected: String,    // 🔗 or [CONN]
    pub disconnected: String, // 🔌 or [DISC]
    pub loading: String,      // ⟳ or [...]
}

impl Default for Theme {
    fn default() -> Self {
        Self::dark_modern()
    }
}

impl Theme {
    /// Modern dark theme with teal/blue accents
    pub fn dark_modern() -> Self {
        Theme {
            name: "Dark Modern".to_string(),
            colors: ColorScheme {
                primary: "#00D4AA".to_string(),    // Brighter teal
                secondary: "#17A2B8".to_string(),  // Bootstrap info blue
                background: "#1E1E1E".to_string(), // VS Code dark background
                surface: "#252526".to_string(),    // VS Code sidebar

                text_primary: "#E0E0E0".to_string(), // Brighter light gray
                text_secondary: "#9CDCFE".to_string(), // Light blue
                text_muted: "#6A737D".to_string(),   // Muted gray

                success: "#4EC9B0".to_string(), // Brighter teal green
                warning: "#FFD700".to_string(), // Brighter gold
                error: "#F48771".to_string(),   // Softer red
                info: "#17A2B8".to_string(),    // Cyan

                focus: "#00FFD4".to_string(),     // Bright cyan focus
                selection: "#264F78".to_string(), // VS Code selection
                hover: "#2A2D2E".to_string(),     // Subtle hover

                method_get: "#4EC9B0".to_string(),    // Teal green
                method_post: "#569CD6".to_string(),   // Brighter blue
                method_put: "#CE9178".to_string(),    // Soft orange
                method_patch: "#C586C0".to_string(),  // Soft purple
                method_delete: "#F48771".to_string(), // Soft red

                border_normal: "#3C3C3C".to_string(), // Dark gray
                border_focus: "#00D4AA".to_string(),  // Teal focus
                border_accent: "#569CD6".to_string(), // Bright blue
            },
            styles: StyleScheme {
                use_bold: true,
                use_italic: false,
                use_underline: false,
                border_style: BorderStyle::Rounded,
            },
            symbols: SymbolScheme::nerd_font(),
        }
    }

    /// Light theme with blue accents
    pub fn light_modern() -> Self {
        Theme {
            name: "Light Modern".to_string(),
            colors: ColorScheme {
                primary: "#0066CC".to_string(),
                secondary: "#17A2B8".to_string(),
                background: "#FFFFFF".to_string(),
                surface: "#F8F9FA".to_string(),

                text_primary: "#212529".to_string(),
                text_secondary: "#6C757D".to_string(),
                text_muted: "#ADB5BD".to_string(),

                success: "#28A745".to_string(),
                warning: "#FFC107".to_string(),
                error: "#DC3545".to_string(),
                info: "#17A2B8".to_string(),

                focus: "#0066CC".to_string(),
                selection: "#E3F2FD".to_string(),
                hover: "#F5F5F5".to_string(),

                method_get: "#28A745".to_string(),
                method_post: "#0066CC".to_string(),
                method_put: "#FD7E14".to_string(),
                method_patch: "#6F42C1".to_string(),
                method_delete: "#DC3545".to_string(),

                border_normal: "#DEE2E6".to_string(),
                border_focus: "#0066CC".to_string(),
                border_accent: "#17A2B8".to_string(),
            },
            styles: StyleScheme {
                use_bold: true,
                use_italic: false,
                use_underline: false,
                border_style: BorderStyle::Rounded,
            },
            symbols: SymbolScheme::nerd_font(),
        }
    }

    /// Classic terminal theme
    pub fn classic() -> Self {
        Theme {
            name: "Classic".to_string(),
            colors: ColorScheme {
                primary: "#FFFF00".to_string(),    // Yellow
                secondary: "#00FFFF".to_string(),  // Cyan
                background: "#000000".to_string(), // Black
                surface: "#1C1C1C".to_string(),    // Dark gray

                text_primary: "#FFFFFF".to_string(), // White
                text_secondary: "#CCCCCC".to_string(),
                text_muted: "#808080".to_string(),

                success: "#00FF00".to_string(), // Bright green
                warning: "#FFFF00".to_string(), // Yellow
                error: "#FF0000".to_string(),   // Red
                info: "#00FFFF".to_string(),    // Cyan

                focus: "#FFFF00".to_string(),
                selection: "#333333".to_string(),
                hover: "#2C2C2C".to_string(),

                method_get: "#00FF00".to_string(),
                method_post: "#00FFFF".to_string(),
                method_put: "#FF8000".to_string(),
                method_patch: "#FF00FF".to_string(),
                method_delete: "#FF0000".to_string(),

                border_normal: "#808080".to_string(),
                border_focus: "#FFFF00".to_string(),
                border_accent: "#00FFFF".to_string(),
            },
            styles: StyleScheme {
                use_bold: true,
                use_italic: false,
                use_underline: true,
                border_style: BorderStyle::Sharp,
            },
            symbols: SymbolScheme::ascii(),
        }
    }

    /// Parse hex color to ratatui Color
    pub fn parse_color(hex: &str) -> Color {
        if hex.is_ascii() && hex.starts_with('#') && hex.len() == 7 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&hex[1..3], 16),
                u8::from_str_radix(&hex[3..5], 16),
                u8::from_str_radix(&hex[5..7], 16),
            ) {
                return Color::Rgb(r, g, b);
            }
        }

        // Fallback to named colors
        match hex.to_lowercase().as_str() {
            "black" => Color::Black,
            "red" => Color::Red,
            "green" => Color::Green,
            "yellow" => Color::Yellow,
            "blue" => Color::Blue,
            "magenta" => Color::Magenta,
            "cyan" => Color::Cyan,
            "white" => Color::White,
            "gray" | "grey" => Color::Gray,
            "darkgray" | "darkgrey" => Color::DarkGray,
            "lightred" => Color::LightRed,
            "lightgreen" => Color::LightGreen,
            "lightyellow" => Color::LightYellow,
            "lightblue" => Color::LightBlue,
            "lightmagenta" => Color::LightMagenta,
            "lightcyan" => Color::LightCyan,
            _ => Color::White, // Default fallback
        }
    }

    /// Get style for primary text
    pub fn primary_text(&self) -> Style {
        Style::default().fg(Self::parse_color(&self.colors.text_primary))
    }

    /// Get style for secondary text
    pub fn secondary_text(&self) -> Style {
        Style::default().fg(Self::parse_color(&self.colors.text_secondary))
    }

    /// Get style for muted text
    pub fn muted_text(&self) -> Style {
        Style::default().fg(Self::parse_color(&self.colors.text_muted))
    }

    /// Get style for focused elements
    pub fn focus_style(&self) -> Style {
        let mut style = Style::default().fg(Self::parse_color(&self.colors.focus));
        if self.styles.use_bold {
            style = style.add_modifier(Modifier::BOLD);
        }
        style
    }

    /// Get style for selected elements
    pub fn selection_style(&self) -> Style {
        Style::default()
            .bg(Self::parse_color(&self.colors.selection))
            .fg(Self::parse_color(&self.colors.text_primary))
    }

    /// Get style for HTTP method
    pub fn method_style(&self, method: &str) -> Style {
        let color = match method.to_uppercase().as_str() {
            "GET" => &self.colors.method_get,
            "POST" => &self.colors.method_post,
            "PUT" => &self.colors.method_put,
            "PATCH" => &self.colors.method_patch,
            "DELETE" => &self.colors.method_delete,
            _ => &self.colors.text_primary,
        };

        let mut style = Style::default().fg(Self::parse_color(color));
        if self.styles.use_bold {
            style = style.add_modifier(Modifier::BOLD);
        }
        style
    }

    /// Get style for status codes
    pub fn status_style(&self, status: u16) -> Style {
        let color = match status {
            200..=299 => &self.colors.success,
            300..=399 => &self.colors.info,
            400..=499 => &self.colors.warning,
            500..=599 => &self.colors.error,
            _ => &self.colors.text_primary,
        };

        let mut style = Style::default().fg(Self::parse_color(color));
        if self.styles.use_bold {
            style = style.add_modifier(Modifier::BOLD);
        }
        style
    }

    /// Get border style
    pub fn border_style(&self, focused: bool) -> Style {
        let color = if focused {
            &self.colors.border_focus
        } else {
            &self.colors.border_accent
        };
        Style::default().fg(Self::parse_color(color))
    }
}

impl SymbolScheme {
    /// Nerd Font symbols (requires a Nerd Font)
    pub fn nerd_font() -> Self {
        SymbolScheme {
            arrow_right: "▶".to_string(),
            arrow_left: "◀".to_string(),
            arrow_up: "▲".to_string(),
            arrow_down: "▼".to_string(),

            success: "✓".to_string(),
            error: "✗".to_string(),
            warning: "⚠".to_string(),
            info: "ℹ".to_string(),

            powerline_right: "".to_string(),
            powerline_left: "".to_string(),
            powerline_right_thin: "".to_string(),
            powerline_left_thin: "".to_string(),

            checkbox_checked: "☑".to_string(),
            checkbox_unchecked: "☐".to_string(),
            radio_selected: "●".to_string(),
            radio_unselected: "○".to_string(),

            connected: "🔗".to_string(),
            disconnected: "🔌".to_string(),
            loading: "⟳".to_string(),
        }
    }

    /// ASCII-only symbols (compatible with all terminals)
    pub fn ascii() -> Self {
        SymbolScheme {
            arrow_right: ">".to_string(),
            arrow_left: "<".to_string(),
            arrow_up: "^".to_string(),
            arrow_down: "v".to_string(),

            success: "[OK]".to_string(),
            error: "[ERR]".to_string(),
            warning: "[WARN]".to_string(),
            info: "[INFO]".to_string(),

            powerline_right: ">".to_string(),
            powerline_left: "<".to_string(),
            powerline_right_thin: "|".to_string(),
            powerline_left_thin: "|".to_string(),

            checkbox_checked: "[x]".to_string(),
            checkbox_unchecked: "[ ]".to_string(),
            radio_selected: "(*)".to_string(),
            radio_unselected: "( )".to_string(),

            connected: "[CONN]".to_string(),
            disconnected: "[DISC]".to_string(),
            loading: "[...]".to_string(),
        }
    }
}

/// Theme manager for handling multiple themes
#[derive(Debug, Clone)]
pub struct ThemeManager {
    pub themes: HashMap<String, Theme>,
    pub active_theme: String,
}

impl Default for ThemeManager {
    fn default() -> Self {
        let mut themes = HashMap::new();

        let dark_theme = Theme::dark_modern();
        let light_theme = Theme::light_modern();
        let classic_theme = Theme::classic();

        themes.insert(dark_theme.name.clone(), dark_theme.clone());
        themes.insert(light_theme.name.clone(), light_theme);
        themes.insert(classic_theme.name.clone(), classic_theme);

        ThemeManager {
            themes,
            active_theme: dark_theme.name,
        }
    }
}

impl ThemeManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_active_theme(&self) -> &Theme {
        self.themes
            .get(&self.active_theme)
            .unwrap_or_else(|| self.themes.values().next().unwrap())
    }

    pub fn set_active_theme(&mut self, theme_name: &str) -> bool {
        if self.themes.contains_key(theme_name) {
            self.active_theme = theme_name.to_string();
            true
        } else {
            false
        }
    }

    pub fn add_theme(&mut self, theme: Theme) {
        self.themes.insert(theme.name.clone(), theme);
    }

    pub fn get_theme_names(&self) -> Vec<String> {
        self.themes.keys().cloned().collect()
    }

    pub fn get_theme(&self, name: &str) -> Option<&Theme> {
        self.themes.get(name)
    }
}

impl Default for ColorScheme {
    fn default() -> Self {
        Theme::dark_modern().colors
    }
}
impl Default for StyleScheme {
    fn default() -> Self {
        Theme::dark_modern().styles
    }
}
impl Default for SymbolScheme {
    fn default() -> Self {
        Self::ascii()
    }
}
