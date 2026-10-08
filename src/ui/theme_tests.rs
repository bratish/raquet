#[cfg(test)]
mod tests {
    use crate::ui::theme::*;
    use ratatui::style::Color;

    #[test]
    fn test_theme_creation() {
        let theme = Theme::dark_modern();
        assert_eq!(theme.name, "Dark Modern");
        assert!(theme.colors.primary.starts_with('#'));
        assert!(theme.styles.use_bold);
    }

    #[test]
    fn test_color_parsing() {
        // Test hex color parsing
        let red = Theme::parse_color("#FF0000");
        assert_eq!(red, Color::Rgb(255, 0, 0));

        let blue = Theme::parse_color("#0066CC");
        assert_eq!(blue, Color::Rgb(0, 102, 204));

        // Test named color parsing
        let red_named = Theme::parse_color("red");
        assert_eq!(red_named, Color::Red);

        let yellow_named = Theme::parse_color("yellow");
        assert_eq!(yellow_named, Color::Yellow);

        // Test fallback
        let invalid = Theme::parse_color("invalid");
        assert_eq!(invalid, Color::White);
    }

    #[test]
    fn test_method_styles() {
        let theme = Theme::dark_modern();

        let get_style = theme.method_style("GET");
        let post_style = theme.method_style("POST");
        let delete_style = theme.method_style("DELETE");

        // Each method should have different colors
        assert_ne!(get_style.fg, post_style.fg);
        assert_ne!(post_style.fg, delete_style.fg);
    }

    #[test]
    fn test_status_styles() {
        let theme = Theme::dark_modern();

        let success_style = theme.status_style(200);
        let redirect_style = theme.status_style(301);
        let client_error_style = theme.status_style(404);
        let server_error_style = theme.status_style(500);

        // Each status range should have different colors
        assert_ne!(success_style.fg, redirect_style.fg);
        assert_ne!(redirect_style.fg, client_error_style.fg);
        assert_ne!(client_error_style.fg, server_error_style.fg);
    }

    #[test]
    fn test_symbol_schemes() {
        let nerd_font = SymbolScheme::nerd_font();
        let ascii = SymbolScheme::ascii();

        // Nerd font symbols should be different from ASCII
        assert_ne!(nerd_font.arrow_right, ascii.arrow_right);
        assert_ne!(nerd_font.success, ascii.success);
        assert_ne!(nerd_font.checkbox_checked, ascii.checkbox_checked);

        // ASCII symbols should not contain unicode
        assert!(ascii.arrow_right.is_ascii());
        assert!(ascii.success.is_ascii());
        assert!(ascii.checkbox_checked.is_ascii());
    }

    #[test]
    fn test_theme_manager() {
        let mut manager = ThemeManager::new();

        // Should have default themes
        let theme_names = manager.get_theme_names();
        assert!(theme_names.contains(&"Dark Modern".to_string()));
        assert!(theme_names.contains(&"Light Modern".to_string()));
        assert!(theme_names.contains(&"Classic".to_string()));

        // Should be able to get active theme
        let active = manager.get_active_theme();
        assert_eq!(active.name, "Dark Modern");

        // Should be able to switch themes
        assert!(manager.set_active_theme("Light Modern"));
        assert_eq!(manager.active_theme, "Light Modern");

        // Should fail to switch to non-existent theme
        assert!(!manager.set_active_theme("Non Existent"));
        assert_eq!(manager.active_theme, "Light Modern"); // Should stay the same
    }

    #[test]
    fn test_custom_theme() {
        let mut manager = ThemeManager::new();

        let custom_theme = Theme {
            name: "Custom".to_string(),
            colors: ColorScheme {
                primary: "#FF5733".to_string(),
                secondary: "#33FF57".to_string(),
                background: "#000000".to_string(),
                surface: "#111111".to_string(),
                text_primary: "#FFFFFF".to_string(),
                text_secondary: "#CCCCCC".to_string(),
                text_muted: "#666666".to_string(),
                success: "#00FF00".to_string(),
                warning: "#FFFF00".to_string(),
                error: "#FF0000".to_string(),
                info: "#00FFFF".to_string(),
                focus: "#FF5733".to_string(),
                selection: "#333333".to_string(),
                hover: "#222222".to_string(),
                method_get: "#00FF00".to_string(),
                method_post: "#0066CC".to_string(),
                method_put: "#FF8000".to_string(),
                method_patch: "#6F42C1".to_string(),
                method_delete: "#FF0000".to_string(),
                border_normal: "#444444".to_string(),
                border_focus: "#FF5733".to_string(),
                border_accent: "#33FF57".to_string(),
            },
            styles: StyleScheme {
                use_bold: false,
                use_italic: true,
                use_underline: false,
                border_style: BorderStyle::Sharp,
            },
            symbols: SymbolScheme::ascii(),
        };

        manager.add_theme(custom_theme.clone());

        // Should be able to get the custom theme
        let retrieved = manager.get_theme("Custom").unwrap();
        assert_eq!(retrieved.name, "Custom");
        assert_eq!(retrieved.colors.primary, "#FF5733");

        // Should be able to switch to custom theme
        assert!(manager.set_active_theme("Custom"));
        assert_eq!(manager.active_theme, "Custom");
    }

    #[test]
    fn test_border_styles() {
        let theme = Theme::dark_modern();

        let normal_border = theme.border_style(false);
        let focused_border = theme.border_style(true);

        // Focused border should be different from normal
        assert_ne!(normal_border.fg, focused_border.fg);
    }

    #[test]
    fn test_built_in_themes() {
        let dark = Theme::dark_modern();
        let light = Theme::light_modern();
        let classic = Theme::classic();

        // Each theme should have different characteristics
        assert_ne!(dark.colors.background, light.colors.background);
        assert_ne!(light.colors.background, classic.colors.background);

        // Classic should use ASCII symbols by default
        assert!(classic.symbols.arrow_right.is_ascii());

        // Dark and light should use nerd fonts by default
        assert!(!dark.symbols.arrow_right.is_ascii());
        assert!(!light.symbols.arrow_right.is_ascii());
    }

    #[test]
    fn test_theme_consistency() {
        let themes = vec![
            Theme::dark_modern(),
            Theme::light_modern(),
            Theme::classic(),
        ];

        for theme in themes {
            // All themes should have proper color formats
            assert!(
                theme.colors.primary.starts_with('#')
                    || theme.colors.primary.chars().all(|c| c.is_alphabetic())
            );
            assert!(
                theme.colors.background.starts_with('#')
                    || theme.colors.background.chars().all(|c| c.is_alphabetic())
            );

            // All themes should have non-empty symbols
            assert!(!theme.symbols.arrow_right.is_empty());
            assert!(!theme.symbols.success.is_empty());
            assert!(!theme.symbols.error.is_empty());

            // Method styles should work for all valid methods
            let _get = theme.method_style("GET");
            let _post = theme.method_style("POST");
            let _put = theme.method_style("PUT");
            let _patch = theme.method_style("PATCH");
            let _delete = theme.method_style("DELETE");

            // Status styles should work for all status ranges
            let _success = theme.status_style(200);
            let _redirect = theme.status_style(301);
            let _client_error = theme.status_style(404);
            let _server_error = theme.status_style(500);
        }
    }

    #[test]
    fn test_style_application() {
        let theme = Theme::dark_modern();

        // Test that styles can be applied without panic
        let primary = theme.primary_text();
        let secondary = theme.secondary_text();
        let muted = theme.muted_text();
        let focus = theme.focus_style();
        let selection = theme.selection_style();

        // Styles should be different
        assert_ne!(primary.fg, secondary.fg);
        assert_ne!(secondary.fg, muted.fg);
        assert_ne!(focus.fg, selection.bg);
    }

    #[test]
    fn test_edge_cases() {
        let theme = Theme::dark_modern();

        // Test unknown method
        let unknown_method = theme.method_style("UNKNOWN");
        assert!(unknown_method.fg.is_some());

        // Test edge status codes
        let unknown_status = theme.status_style(999);
        assert!(unknown_status.fg.is_some());

        // Test invalid status code
        let zero_status = theme.status_style(0);
        assert!(zero_status.fg.is_some());
    }
}
