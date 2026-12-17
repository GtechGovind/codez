//! The look of Mermaid diagrams: our colours under the names that Mermaid knows.

use gpui_kit::{Hsla, Rgba};
use serde_json::{Map, Value, json};

use super::{Colors, tokens::FONT};

/// Mermaid's settings for one theme.
pub fn config(colors: &Colors, is_dark: bool) -> Value {
    let tint = |color: Hsla, strength| colors.sheet.blend(color.opacity(strength));
    let mut theme = Map::new();
    let mut set = |name: &str, color: Hsla| theme.insert(name.into(), css(color).into());
    for (names, color) in [
        ("background edgeLabelBackground rowOdd altSectionBkgColor", colors.sheet),
        ("primaryColor", colors.fill),
        ("secondaryColor tertiaryColor clusterBkg rowEven sectionBkgColor sectionBkgColor2", colors.group),
        ("primaryBorderColor secondaryBorderColor tertiaryBorderColor clusterBorder", colors.off),
        ("activationBkgColor gridColor", colors.off),
        ("lineColor signalColor", colors.secondary),
        ("textColor titleColor primaryTextColor secondaryTextColor tertiaryTextColor", colors.ink),
        ("noteTextColor signalTextColor", colors.ink),
        ("taskTextColor taskTextLightColor taskTextDarkColor taskTextOutsideColor", colors.ink),
        ("noteBkgColor", colors.working_fill),
        ("noteBorderColor", tint(colors.working, 0.4)),
        ("pieStrokeColor pieOuterStrokeColor", colors.sheet),
        ("taskBkgColor", tint(colors.accent, 0.25)),
        ("taskBorderColor", colors.accent),
        ("activeTaskBkgColor", tint(colors.working, 0.3)),
        ("activeTaskBorderColor", colors.working),
        ("doneTaskBkgColor", tint(colors.done, 0.25)),
        ("doneTaskBorderColor", colors.done),
        ("critBkgColor", tint(colors.stop, 0.25)),
        ("critBorderColor todayLineColor", colors.stop),
    ] {
        for name in names.split(' ') {
            set(name, color);
        }
    }
    // The colours of slices, branches and sections, in turn.
    let series = [colors.accent, colors.ember, colors.done, colors.purple, colors.working, colors.stop];
    for number in 0..12 {
        let color = series[number % series.len()];
        let pale = tint(color, if number < series.len() { 0.3 } else { 0.5 });
        set(&format!("cScale{number}"), pale);
        set(&format!("cScaleLabel{number}"), colors.ink);
        set(&format!("pie{}", number + 1), pale);
        if number < 8 {
            set(&format!("git{number}"), tint(color, 0.5));
            set(&format!("gitBranchLabel{number}"), colors.ink);
        }
    }
    for (name, value) in [
        ("fontFamily", FONT),
        ("fontSize", "14px"),
        ("pieOpacity", "1"),
        ("pieTitleTextSize", "17px"),
        ("pieSectionTextSize", "13px"),
        ("pieLegendTextSize", "14px"),
    ] {
        theme.insert(name.into(), value.into());
    }
    theme.insert("darkMode".into(), is_dark.into());
    json!({
        "theme": "base",
        "darkMode": is_dark,
        "fontFamily": FONT,
        "themeVariables": theme,
        // Keeps the arrows away from the title of a group.
        "flowchart": { "subGraphTitleMargin": { "top": 4, "bottom": 20 } },
    })
}

/// Sets the colour of text on a fill that the source chose itself. Such a fill is mostly pale, also when
/// the theme is dark, and often nothing is said about the text.
pub fn with_readable_text(source: &str, colors: &Colors, is_dark: bool) -> String {
    let (dark, light) = if is_dark { (colors.on_ink, colors.ink) } else { (colors.ink, colors.on_ink) };
    let mut lines = source.lines().map(|line| match own_fill(line) {
        Some(fill) => {
            let is_pale = 0.299 * fill.r + 0.587 * fill.g + 0.114 * fill.b > 0.5;
            let styles = line.trim_end().trim_end_matches(';');
            format!("{styles},color:{}", css(if is_pale { dark } else { light }))
        }
        None => line.to_owned(),
    });
    let first = lines.next().unwrap_or_default();
    lines.fold(first, |source, line| source + "\n" + &line)
}

/// The fill in a line such as `style A fill:#fdd,stroke:#333`, if it sets no colour for the text.
fn own_fill(line: &str) -> Option<Rgba> {
    let line = line.trim().trim_end_matches(';');
    let (_, rest) = line.strip_prefix("style ").or(line.strip_prefix("classDef "))?.trim().split_once(' ')?;
    let mut styles = rest.split(',').filter_map(|style| style.split_once(':'));
    if styles.clone().any(|(name, _)| name.trim() == "color") {
        return None;
    }
    let (_, fill) = styles.find(|(name, _)| name.trim() == "fill")?;
    Rgba::try_from(fill.trim()).ok()
}

/// `#rrggbb`
fn css(color: Hsla) -> String {
    let color = Rgba::from(color);
    let [r, g, b] = [color.r, color.g, color.b].map(|part| (part * 255.0).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_on_an_own_fill_can_be_read() {
        let colors = Colors::dark();
        let of = |line: &str| with_readable_text(line, &colors, true);
        assert_eq!(of("  style A fill:#fdd,stroke:#333;"), "  style A fill:#fdd,stroke:#333,color:#1d1d1f");
        assert_eq!(of("classDef big fill:#112233"), "classDef big fill:#112233,color:#f2f2f3");
        for same in ["style A fill:#fdd,color:#000", "style A stroke:#333", "A[fill:#fdd] --> B", "a\nb", ""]
        {
            assert_eq!(of(same), same);
        }
    }
}
