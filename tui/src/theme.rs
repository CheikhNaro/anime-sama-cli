use ratatui::style::Color;

/// Palette inspirée de Solus (thème Anime Violet par défaut).
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub primary: Color,
    pub secondary: Color,
    pub accent: Color,
    pub border_idle: Color,
    pub border_focus: Color,
    pub text: Color,
    pub text_dim: Color,
    pub divider: Color,
    pub success: Color,
    pub error: Color,
    pub highlight_bg: Color,
}

pub const SOLUS_THEME: Theme = Theme {
    primary: Color::Rgb(189, 147, 249),      // Lavender Purple
    secondary: Color::Rgb(255, 121, 198),    // Neon Pink
    accent: Color::Rgb(251, 191, 36),        // Star Amber
    border_idle: Color::Rgb(55, 45, 75),     // Deep Plum
    border_focus: Color::Rgb(189, 147, 249), // Glowing Lavender
    text: Color::White,
    text_dim: Color::Rgb(165, 150, 190),
    divider: Color::Rgb(75, 58, 100),
    success: Color::Rgb(80, 250, 123),
    error: Color::Rgb(255, 85, 85),
    highlight_bg: Color::Rgb(40, 35, 56),
};
