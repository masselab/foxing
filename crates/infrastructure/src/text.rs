pub fn html_to_plain_text(raw: &str) -> String {
    let replaced_breaks = raw
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("</p>", "\n\n")
        .replace("</div>", "\n");

    let mut inside_tag = false;
    let mut stripped = String::with_capacity(replaced_breaks.len());
    for ch in replaced_breaks.chars() {
        if ch == '<' {
            inside_tag = true;
        } else if ch == '>' {
            inside_tag = false;
        } else if !inside_tag {
            stripped.push(ch);
        }
    }

    let decoded = html_escape::decode_html_entities(&stripped).to_string();

    let mut lines: Vec<String> = Vec::new();
    for line in decoded.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            let normalized_line = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
            lines.push(normalized_line);
        } else if lines.last().map(|l| !l.is_empty()).unwrap_or(false) {
            lines.push(String::new());
        }
    }

    lines.join("\n").trim().to_string()
}

pub fn spaces_for_control_characters(raw: &str) -> String {
    replace_runs_with_space(raw, |c| c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
}

pub fn single_line_text(raw: &str) -> String {
    replace_runs_with_space(raw, char::is_control)
        .trim()
        .to_string()
}

fn replace_runs_with_space(raw: &str, forbidden: impl Fn(char) -> bool) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    let mut previous_was_replaced = false;
    for c in raw.chars() {
        let replaced = forbidden(c);
        if !replaced {
            cleaned.push(c);
        } else if !previous_was_replaced {
            cleaned.push(' ');
        }
        previous_was_replaced = replaced;
    }
    cleaned
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_html_to_plain_text_strips_tags_and_decodes_entities() {
        let input = "<b>A highly personal love letter</b> <br><br><b>&ldquo;This intimate look&rdquo;&mdash;<i>Review</i></b>";
        let cleaned = html_to_plain_text(input);
        assert_eq!(
            cleaned,
            "A highly personal love letter\n\n“This intimate look”—Review"
        );
    }

    #[test]
    fn test_html_to_plain_text_handles_accents_and_combining_chars() {
        let input = "Me&#769;xico &eacute;t&eacute; Rick Marti&#769;nez";
        let cleaned = html_to_plain_text(input);
        assert_eq!(cleaned, "Me\u{301}xico été Rick Marti\u{301}nez");
    }

    #[test]
    fn test_html_to_plain_text_handles_empty_and_plain_text() {
        assert_eq!(html_to_plain_text(""), "");
        assert_eq!(html_to_plain_text("Just plain text"), "Just plain text");
    }

    #[test]
    fn single_line_text_turns_every_control_character_into_one_space() {
        assert_eq!(
            single_line_text("\u{1}Title\u{1}\u{7f}Part\tTwo\r\nEnd\u{0}"),
            "Title Part Two End"
        );
    }
}
