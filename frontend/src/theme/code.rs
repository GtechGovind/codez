//! Colours inside code blocks: the syntax of common languages, and red and green lines in diffs.

use std::{cell::RefCell, collections::HashMap, ops::Range};

use gpui_kit::{
    App, HighlightStyle, Hsla,
    base::text::TextViewDefaults,
    component::{
        Rope,
        highlighter::{HighlightTheme, SyntaxHighlighter},
    },
};
use serde_json::json;

use super::Colors;

pub type Highlights = Vec<(Range<usize>, HighlightStyle)>;

/// Colours every code block in the app. Call it after each change of the theme.
pub fn install(colors: &Colors, is_dark: bool, cx: &mut App) {
    let syntax = syntax_theme(colors, is_dark);
    let diff = DiffColors::of(colors);
    TextViewDefaults::global(cx)
        .with_code_block_highlighter(move |block| {
            let code = block.code();
            let language = block.lang().unwrap_or_default();
            match is_diff(&language, &code) {
                true => diff.highlights(&code),
                false => syntax_highlights(&language, &code, &syntax),
            }
        })
        .install(cx);
}

/// The colours of a file. `language` is the ending of its name. A `.diff` or `.patch` gets red and green
/// lines, as in the chat.
pub fn highlights(language: &str, code: &str, colors: &Colors, is_dark: bool) -> Highlights {
    match is_diff(language, code) {
        true => DiffColors::of(colors).highlights(code),
        false => syntax_highlights(language, code, &syntax_theme(colors, is_dark)),
    }
}

/// The colours of a block of code in the light and in the dark theme, from one reading of it. Safe on any
/// thread, so that a reply can colour its code while it is parsed, away from the window.
pub fn highlights_of_both(language: &str, code: &str) -> [Highlights; 2] {
    let colors = [Colors::light(), Colors::dark()];
    if is_diff(language, code) {
        return colors.map(|colors| DiffColors::of(&colors).highlights(code));
    }
    thread_local! {
        static THEMES: [HighlightTheme; 2] =
            [syntax_theme(&Colors::light(), false), syntax_theme(&Colors::dark(), true)];
    }
    THEMES.with(|[light, dark]| syntax_highlights_in(language, code, [light, dark]))
}

/// GPUI Kit takes these colours only in the form of a theme file.
fn syntax_theme(colors: &Colors, is_dark: bool) -> HighlightTheme {
    let (name, appearance) = if is_dark { ("Codez dark", "dark") } else { ("Codez light", "light") };
    let [keyword, string, comment, number, function, kind] = match is_dark {
        true => ["#F0906E", "#8CCF9E", "#8F8F95", "#E8B765", "#82B4F5", "#BFA5F5"],
        false => ["#A8401F", "#2B7A48", "#76726B", "#8A5A00", "#1C5FAE", "#6A45B5"],
    };
    let quiet = colors.secondary;
    let theme = json!({
        "name": name,
        "appearance": appearance,
        "style": { "syntax": {
            "attribute": { "color": number },
            "boolean": { "color": number },
            "comment": { "color": comment, "font_style": "italic" },
            "constant": { "color": number },
            "constructor": { "color": kind },
            "emphasis": { "font_style": "italic" },
            "emphasis.strong": { "font_weight": 600 },
            "enum": { "color": kind },
            "function": { "color": function },
            "keyword": { "color": keyword },
            "label": { "color": number },
            "link_text": { "color": function },
            "link_uri": { "color": function },
            "number": { "color": number },
            "operator": { "color": quiet },
            "preproc": { "color": keyword },
            "property": { "color": function },
            "punctuation": { "color": quiet },
            "string": { "color": string },
            "string.escape": { "color": number },
            "string.regex": { "color": number },
            "tag": { "color": keyword },
            "text.literal": { "color": string },
            "title": { "color": keyword, "font_weight": 600 },
            "type": { "color": kind },
            "variable.special": { "color": keyword },
            "variant": { "color": kind },
        } }
    });
    serde_json::from_value(theme).expect("the syntax theme is valid")
}

fn syntax_highlights(language: &str, code: &str, theme: &HighlightTheme) -> Highlights {
    let [highlights] = syntax_highlights_in(language, code, [theme]);
    highlights
}

/// The code is read once, and coloured with each theme.
fn syntax_highlights_in<const N: usize>(
    language: &str,
    code: &str,
    themes: [&HighlightTheme; N],
) -> [Highlights; N] {
    // To make one is slow, because it prepares the grammar.
    thread_local! {
        static HIGHLIGHTERS: RefCell<HashMap<String, SyntaxHighlighter>> = RefCell::default();
    }
    if language.is_empty() {
        return themes.map(|_| Vec::new());
    }
    let language = grammar_of(language);
    HIGHLIGHTERS.with_borrow_mut(|highlighters| {
        let highlighter =
            highlighters.entry(language).or_insert_with_key(|language| SyntaxHighlighter::new(language));
        highlighter.update(None, &Rope::from_str(code), None);
        themes.map(|theme| highlighter.styles(&(0..code.len()), theme))
    })
}

/// The grammar for what the AI writes behind the fence. GPUI Kit itself knows `rs`, `py`, `ts` and such.
fn grammar_of(language: &str) -> String {
    let language = language.to_lowercase();
    match language.as_str() {
        "shell" | "zsh" | "console" | "shellsession" => "bash".into(),
        "jsx" | "mjs" | "cjs" => "javascript".into(),
        "h" => "c".into(),
        "hpp" | "cc" | "cxx" => "cpp".into(),
        "golang" => "go".into(),
        "htm" | "xml" | "svg" => "html".into(),
        "postgresql" | "mysql" | "sqlite" => "sql".into(),
        _ => language,
    }
}

/// The AI does not always name the language of a patch.
fn is_diff(language: &str, code: &str) -> bool {
    match language.to_lowercase().as_str() {
        "diff" | "patch" => true,
        "" => code.starts_with("diff --git ") || (code.starts_with("--- ") && code.contains("\n+++ ")),
        _ => false,
    }
}

struct DiffColors {
    added: HighlightStyle,
    removed: HighlightStyle,
    place: HighlightStyle,
    file: HighlightStyle,
}

impl DiffColors {
    fn of(colors: &Colors) -> Self {
        let text = |color: Hsla| HighlightStyle { color: Some(color), ..HighlightStyle::default() };
        let line =
            |color, fill: Hsla| HighlightStyle { background_color: Some(fill.opacity(0.16)), ..text(color) };
        Self {
            added: line(colors.done_text, colors.done),
            removed: line(colors.stop_text, colors.stop),
            place: text(colors.accent),
            file: text(colors.secondary),
        }
    }

    fn highlights(&self, code: &str) -> Highlights {
        let mut start = 0;
        // Before the first `@@` there are file names, also with `+++` and `---`.
        let mut is_inside = false;
        let mut highlights = Vec::new();
        for line in code.split_inclusive('\n') {
            let range = start..start + line.trim_end_matches('\n').len();
            start += line.len();
            highlights.extend(self.line(line, &mut is_inside).map(|style| (range, style)));
        }
        highlights
    }

    fn line(&self, line: &str, is_inside: &mut bool) -> Option<HighlightStyle> {
        let is_header = line.starts_with("diff --git ") || line.starts_with("index ");
        if is_header {
            *is_inside = false;
            return Some(self.file);
        }
        if line.starts_with("@@") {
            *is_inside = true;
            return Some(self.place);
        }
        if !*is_inside && (line.starts_with("+++ ") || line.starts_with("--- ")) {
            return Some(self.file);
        }
        match line.as_bytes().first()? {
            b'+' => Some(self.added),
            b'-' => Some(self.removed),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIFF: &str = "--- a/x.rs\n+++ b/x.rs\n@@ -1,2 +1,2 @@\n same\n-old\n+new\n--- removed dashes\n";

    #[test]
    fn a_diff_has_red_and_green_lines() {
        let colors = Colors::light();
        let styles = DiffColors::of(&colors).highlights(DIFF);
        let color_of = |text: &str| {
            let start = DIFF.find(text).unwrap();
            let style = styles.iter().find(|(range, _)| range.start == start);
            style.and_then(|(_, style)| style.color)
        };
        assert_eq!(color_of("+new"), Some(colors.done_text));
        assert_eq!(color_of("-old"), Some(colors.stop_text));
        assert_eq!(color_of("--- a/x.rs"), Some(colors.secondary));
        assert_eq!(color_of("--- removed"), Some(colors.stop_text));
        assert_eq!(color_of(" same"), None);
    }

    #[test]
    fn a_patch_without_a_language_is_found() {
        assert!(is_diff("", DIFF));
        assert!(is_diff("Patch", ""));
        assert!(!is_diff("", "- one\n- two"));
        assert!(!is_diff("yaml", "--- \n+++ "));
    }

    #[test]
    fn both_themes_are_coloured_at_once() {
        let [light, dark] = highlights_of_both("rust", "fn main() {}");
        let theme = |colors: &Colors, is_dark| {
            syntax_highlights("rust", "fn main() {}", &syntax_theme(colors, is_dark))
        };
        assert_eq!(light, theme(&Colors::light(), false));
        assert_eq!(dark, theme(&Colors::dark(), true));
        assert_ne!(light, dark);
        let [light, _] = highlights_of_both("diff", DIFF);
        assert_eq!(light, DiffColors::of(&Colors::light()).highlights(DIFF));
    }

    #[test]
    fn common_languages_have_colours() {
        for is_dark in [false, true] {
            let colors = if is_dark { Colors::dark() } else { Colors::light() };
            let theme = syntax_theme(&colors, is_dark);
            for (language, code) in [
                ("rust", "fn main() {}"),
                ("Python", "def f(): return 1"),
                ("js", "const a = 1"),
                ("ts", "const a: number = 1"),
                ("tsx", "const a = <b>1</b>"),
                ("json", r#"{"a": 1}"#),
                ("sh", "if true; then echo \"a\"; fi"),
                ("html", "<p class=\"a\">b</p>"),
                ("css", "a { color: red; }"),
                ("go", "func main() {}"),
                ("java", "class A {}"),
                ("c", "int main() { return 1; }"),
                ("cpp", "class A { int b; };"),
                ("sql", "SELECT a FROM b"),
                ("yaml", "a: 1"),
                ("toml", "a = 1"),
                ("markdown", "# A"),
            ] {
                let styles = syntax_highlights(language, code, &theme);
                assert!(styles.iter().any(|(_, style)| style.color.is_some()), "{language}");
            }
        }
    }
}
