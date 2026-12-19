//! Reading the text of an SVG: its size, and making an ` ```svg ` block of a reply safe to draw.

/// The size of a drawing: from the `width` and `height` of its `<svg>`, or from its `viewBox`.
pub fn size_of(svg: &str) -> Option<(f32, f32)> {
    let tag = root_tag(svg)?;
    let length =
        |name: &str| attribute(tag, name).and_then(|value| number(value.trim().trim_end_matches("px")));
    let view_box = attribute(tag, "viewBox").and_then(|numbers| {
        let mut numbers = numbers.split([' ', ',']).filter(|part| !part.is_empty()).skip(2).map(number);
        Some((numbers.next()??, numbers.next()??))
    });
    let size = match (length("width"), length("height"), view_box) {
        (Some(width), Some(height), _) => (width, height),
        (Some(width), None, Some((w, h))) => (width, width * h / w),
        (None, Some(height), Some((w, h))) => (height * w / h, height),
        (_, _, Some(view_box)) => view_box,
        _ => return None,
    };
    (size.0 > 0.0 && size.1 > 0.0 && size.0.is_finite() && size.1.is_finite()).then_some(size)
}

/// The SVG without what could reach out of it: scripts, and links to anything but its own parts and
/// pictures written into it. Text that the agent read can make it write any SVG.
pub fn sanitized(svg: &str) -> String {
    without_links(&without_scripts(svg))
}

fn root_tag(svg: &str) -> Option<&str> {
    let start = svg.find("<svg")?;
    let end = start + svg[start..].find('>')?;
    Some(&svg[start..end])
}

/// The value of ` name="…"` in a tag.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(at) = rest.find(name) {
        let before = rest[..at].chars().last();
        let after = rest[at + name.len()..].trim_start();
        rest = &rest[at + name.len()..];
        if !before.is_some_and(char::is_whitespace) {
            continue;
        }
        let Some(value) = after.strip_prefix('=') else { continue };
        let value = value.trim_start();
        let quote = value.chars().next().filter(|quote| *quote == '"' || *quote == '\'')?;
        return value[1..].split_once(quote).map(|(value, _)| value);
    }
    None
}

fn number(text: &str) -> Option<f32> {
    text.trim().parse().ok()
}

fn without_scripts(svg: &str) -> String {
    let mut kept = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(start) = find_ignoring_case(rest, "<script") {
        kept.push_str(&rest[..start]);
        let tag_end = rest[start..].find('>').map_or(rest.len(), |end| start + end + 1);
        rest = if rest[..tag_end].ends_with("/>") {
            &rest[tag_end..]
        } else {
            match find_ignoring_case(&rest[tag_end..], "</script") {
                Some(close) => {
                    let close = tag_end + close;
                    rest[close..].find('>').map_or("", |end| &rest[close + end + 1..])
                }
                None => "",
            }
        };
    }
    kept.push_str(rest);
    kept
}

/// Empties every `href` that leads out of the SVG.
fn without_links(svg: &str) -> String {
    let mut kept = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(at) = find_ignoring_case(rest, "href") {
        let after = &rest[at + 4..];
        let value = after.trim_start().strip_prefix('=').map(str::trim_start);
        let quote =
            value.and_then(|value| value.chars().next()).filter(|quote| *quote == '"' || *quote == '\'');
        let (Some(value), Some(quote)) = (value, quote) else {
            kept.push_str(&rest[..at + 4]);
            rest = after;
            continue;
        };
        let value_start = rest.len() - value.len() + 1;
        let Some(length) = rest[value_start..].find(quote) else {
            kept.push_str(&rest[..value_start]);
            rest = "";
            break;
        };
        let link = &rest[value_start..value_start + length];
        kept.push_str(&rest[..value_start]);
        if is_inside(link) {
            kept.push_str(link);
        }
        rest = &rest[value_start + length..];
    }
    kept.push_str(rest);
    kept
}

/// A part of the SVG itself, or a picture written into it.
fn is_inside(link: &str) -> bool {
    let link = link.trim();
    link.starts_with('#') || link.get(..11).is_some_and(|start| start.eq_ignore_ascii_case("data:image/"))
}

fn find_ignoring_case(text: &str, part: &str) -> Option<usize> {
    text.as_bytes().windows(part.len()).position(|window| window.eq_ignore_ascii_case(part.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_comes_from_the_svg_tag() {
        assert_eq!(size_of(r#"<svg width="40" height="20px">"#), Some((40.0, 20.0)));
        assert_eq!(size_of(r#"<svg viewBox="0 0 300 100" width="150">"#), Some((150.0, 50.0)));
        assert_eq!(size_of(r#"<svg width="100%" viewBox="0,0,30,10">"#), Some((30.0, 10.0)));
        assert_eq!(size_of(r#"<svg stroke-width="2" viewBox="0 0 30 10">"#), Some((30.0, 10.0)));
        assert_eq!(size_of("<svg>"), None);
        assert_eq!(size_of("no svg"), None);
    }

    #[test]
    fn an_svg_cannot_reach_out() {
        let svg = r##"<svg><SCRIPT>alert(1)</script><use href="#a"/><image xlink:href='https://x.io/a.png?k=1'/><image href="data:image/png;base64,aGk="/><image href = "/etc/a.png"/><script src="x"/></svg>"##;
        assert_eq!(
            sanitized(svg),
            r##"<svg><use href="#a"/><image xlink:href=''/><image href="data:image/png;base64,aGk="/><image href = ""/></svg>"##
        );
        assert_eq!(sanitized("<svg><script>never closed"), "<svg>");
        assert_eq!(
            sanitized("<svg><text>an href is a word</text></svg>"),
            "<svg><text>an href is a word</text></svg>"
        );
    }
}
