//! Comma-separated values as browsers and password managers write them
//! (RFC 4180: fields in double quotes may hold commas, quotes doubled and
//! line breaks). Used to bring passwords in from a file and to give them
//! out again (D-111). Nothing here knows what the columns mean.

/// The rows of `text`, each a list of fields. A byte order mark at the
/// start is skipped, `\r\n` and `\n` both end a row, and a last row that
/// is empty is not a row. A quote left open runs to the end of the text.
pub fn parse(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    // The field began with a quote: whatever stands between its closing
    // quote and the next comma is kept, as spreadsheet programs do.
    let mut chars = text.chars().peekable();
    let mut row_started = false;
    while let Some(c) = chars.next() {
        row_started = true;
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => quoted = false,
                c => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                row_started = false;
            }
            c => field.push(c),
        }
    }
    if row_started {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// One field as it goes into a file: in quotes when it holds a comma, a
/// quote, a line break or space at either end; quotes doubled. A field
/// that a spreadsheet would take for a formula (`=`, `+`, `-`, `@` first)
/// is written as it is: the file is for password managers, which read it
/// as text, and changing a password's first character would break it.
pub fn field(value: &str) -> String {
    let needs = value.contains([',', '"', '\n', '\r']) || value.starts_with(' ') || value.ends_with(' ');
    if needs {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// One row as it goes into a file, ended by `\r\n` as RFC 4180 says.
pub fn row(fields: &[&str]) -> String {
    let mut line = fields.iter().map(|f| field(f)).collect::<Vec<_>>().join(",");
    line.push_str("\r\n");
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_quotes_commas_and_line_breaks() {
        let text = "\u{feff}name,url,username,password,note\r\nA,https://a.example/,ann,\"p,a\"\"ss\",\"two\nlines\"\nB,https://b.example/,,x,\n";
        let rows = parse(text);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0], ["name", "url", "username", "password", "note"]);
        assert_eq!(rows[1], ["A", "https://a.example/", "ann", "p,a\"ss", "two\nlines"]);
        assert_eq!(rows[2], ["B", "https://b.example/", "", "x", ""]);
    }

    #[test]
    fn a_last_line_without_a_break_is_a_row() {
        assert_eq!(parse("a,b\nc,d"), vec![vec!["a", "b"], vec!["c", "d"]]);
        assert_eq!(parse(""), Vec::<Vec<String>>::new());
        assert_eq!(parse("\"open"), vec![vec!["open"]]);
    }

    #[test]
    fn what_is_written_reads_back_the_same() {
        let values = ["plain", "with,comma", "with \"quotes\"", "two\r\nlines", " padded ", "=1+2", ""];
        let text: String = row(&values);
        assert_eq!(parse(&text), vec![values.iter().map(|v| v.to_string()).collect::<Vec<_>>()]);
        assert_eq!(field("=1+2"), "=1+2");
    }
}
