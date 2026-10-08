# Themes

Set the theme in `~/.raquet/config.toml` and restart Raquet:

```toml
[theme]
active_theme = "Dark Modern"
use_nerd_fonts = false
```

The built-in themes are `Dark Modern`, `Light Modern`, and `Classic`. The first uses teal accents, the second uses blue, and Classic uses traditional terminal colors.

`use_nerd_fonts = false` selects text alternatives for theme-managed symbols. Some widgets still use Unicode box drawing, checkmarks, and arrows, so this does not make the entire interface ASCII-only.

## Custom themes

Custom themes inherit omitted fields from the defaults. Set their name and override the fields you need:

```toml
[theme]
active_theme = "My Theme"

[theme.custom_themes."My Theme"]
name = "My Theme"

[theme.custom_themes."My Theme".colors]
focus = "#D79921"
text_primary = "#EBDBB2"
text_muted = "#928374"
surface = "#282828"
success = "#B8BB26"
warning = "#FABD2F"
error = "#FB4934"

[theme.custom_themes."My Theme".styles]
use_bold = true
```

Colors accept six-digit hex values or names such as `red`, `blue`, `white`, `gray`, and `darkgray`. The `lightred`, `lightgreen`, `lightyellow`, `lightblue`, `lightmagenta`, and `lightcyan` variants are also recognized. Unknown colors fall back to white.

The theme currently controls parts of the navigation, status display, text, and focus styling. Several widgets still have fixed colors and borders. Settings such as custom border shapes, italic text, and method colors are not applied consistently across all widgets.

[config.example.toml](config.example.toml) contains a small working example. The full theme data structures and built-in palettes are in `src/ui/theme.rs`.
