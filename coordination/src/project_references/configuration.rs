//! Bounded data-only decoding of the existing platform-specific project lists.
//! A decoded row is not project identity, requiredness or permission to clone.
use super::{project_id, Platform};
use std::collections::HashSet;
pub const MAX_BYTES: usize = 65_536;
const MAX_ROWS: usize = 256;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Size,
    Encoding,
    Csv,
    Schema,
    Project,
}

pub struct Project {
    id: String,
    url: String,
    branch: Option<String>,
}
impl Project {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn url(&self) -> &str {
        &self.url
    }
    pub fn branch(&self) -> Option<&str> {
        self.branch.as_deref()
    }
}

// Strict bounded CSV: quoted commas and doubled quotes are supported; embedded
// control characters/newlines cannot describe a safe setup ID, URL or branch.
fn rows(text: &str) -> Result<Vec<Vec<String>>, Error> {
    #[derive(Clone, Copy)]
    enum State {
        Start,
        Bare,
        Quoted,
        Closed,
    }
    let mut state = State::Start;
    let mut field = String::new();
    let mut row = Vec::new();
    let mut rows = Vec::new();
    let mut chars = text.chars().peekable();
    let mut pending = false;
    while let Some(c) = chars.next() {
        if c.is_control() && !matches!(c, '\r' | '\n') {
            return Err(Error::Csv);
        }
        let separator = matches!(c, ',' | '\r' | '\n') && !matches!(state, State::Quoted);
        if separator {
            row.push(std::mem::take(&mut field));
            state = State::Start;
            if c != ',' {
                if c == '\r' && chars.next() != Some('\n') {
                    return Err(Error::Csv);
                }
                if row != [""] || rows.is_empty() {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
                if rows.len() > MAX_ROWS + 1 {
                    return Err(Error::Size);
                }
                pending = false;
            } else {
                pending = true;
            }
            continue;
        }
        pending = true;
        match (state, c) {
            (State::Start, '"') => state = State::Quoted,
            (State::Start, _) => {
                field.push(c);
                state = State::Bare;
            }
            (State::Bare, '"') => return Err(Error::Csv),
            (State::Bare, _) => field.push(c),
            (State::Quoted, '"') => state = State::Closed,
            (State::Quoted, '\r' | '\n') => return Err(Error::Csv),
            (State::Quoted, _) => field.push(c),
            (State::Closed, '"') => {
                field.push(c);
                state = State::Quoted;
            }
            (State::Closed, _) => return Err(Error::Csv),
        }
    }
    if matches!(state, State::Quoted) {
        return Err(Error::Csv);
    }
    if pending {
        row.push(field);
        rows.push(row);
    }
    if rows.len() > MAX_ROWS + 1 {
        return Err(Error::Size);
    }
    Ok(rows)
}

pub fn decode(bytes: &[u8], platform: Platform) -> Result<Vec<Project>, Error> {
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return Err(Error::Size);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Error::Encoding)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let expected_header = match platform {
        Platform::Linux => "name,url,branch,enabled",
        Platform::Windows => "Name,Url,Folder",
    };
    if text.lines().next() != Some(expected_header) {
        return Err(Error::Schema);
    }
    // The current Bash profile consumer is not a general CSV parser. Refuse
    // quoted Linux rows until the frozen native executor replaces that reader.
    if platform == Platform::Linux && text.contains('"') {
        return Err(Error::Csv);
    }
    let rows = rows(text)?;
    let header: &[&str] = match platform {
        Platform::Linux => &["name", "url", "branch", "enabled"],
        Platform::Windows => &["Name", "Url", "Folder"],
    };
    if rows
        .first()
        .map(|row| row.iter().map(String::as_str).collect::<Vec<_>>())
        .as_deref()
        != Some(header)
    {
        return Err(Error::Schema);
    }
    let mut projects = Vec::new();
    let mut ids = HashSet::new();
    for row in rows.iter().skip(1) {
        if row.len() != header.len() {
            return Err(Error::Schema);
        }
        let (id, url, branch) = match platform {
            Platform::Linux => {
                if !matches!(
                    row[3].to_ascii_lowercase().as_str(),
                    "1" | "true" | "yes" | "y"
                ) {
                    continue;
                }
                (
                    row[0].as_str(),
                    row[1].as_str(),
                    (!row[2].is_empty()).then_some(row[2].as_str()),
                )
            }
            Platform::Windows => {
                if row[1].is_empty() {
                    continue;
                }
                (
                    if row[2].is_empty() {
                        row[0].as_str()
                    } else {
                        row[2].as_str()
                    },
                    row[1].as_str(),
                    None,
                )
            }
        };
        let prefix = if platform == Platform::Windows {
            url.to_ascii_lowercase()
        } else {
            url.to_string()
        };
        if !project_id(id)
            || !ids.insert(id.to_string())
            || !(prefix.starts_with("https://") || prefix.starts_with("git@"))
        {
            return Err(Error::Project);
        }
        projects.push(Project {
            id: id.into(),
            url: url.into(),
            branch: branch.map(Into::into),
        });
    }
    Ok(projects)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn existing_shipped_lists_and_platform_specific_rows_decode_without_side_effects() {
        assert!(decode(
            include_bytes!("../../../linux/repositories.csv"),
            Platform::Linux
        )
        .unwrap()
        .is_empty());
        assert!(decode(
            include_bytes!("../../../windows/chocolatey/tools/repositories.csv"),
            Platform::Windows
        )
        .unwrap()
        .is_empty());
        let linux = decode(b"name,url,branch,enabled\nCourse,https://example.test/a,main,YES\nignored,anything,,false\ncourse,git@example.test:repo,,1\n", Platform::Linux).unwrap();
        assert_eq!(linux.len(), 2);
        assert_eq!(linux[0].id(), "Course");
        assert_eq!(linux[0].branch(), Some("main"));
        assert_eq!(linux[1].id(), "course");
        let windows = decode("\u{feff}Name,Url,Folder\r\nCourse label,https://example.test/学生,Course\r\nSecond,git@example.test:repo,\r\n".as_bytes(), Platform::Windows).unwrap();
        assert_eq!(windows[0].id(), "Course");
        assert_eq!(windows[1].id(), "Second");
        assert!(windows[0].url().ends_with("学生"));
        assert_eq!(windows[1].branch(), None);
    }
    #[test]
    fn quotes_are_csv_data_and_never_shell_or_project_identity() {
        let result = decode(
            b"Name,Url,Folder\n\"Lesson, \"\"one\"\"\",\"https://example.test/a,b\",Course\n",
            Platform::Windows,
        )
        .unwrap();
        assert_eq!(result[0].id(), "Course");
        assert_eq!(result[0].url(), "https://example.test/a,b");
        for bytes in [
            b"Name,Url,Folder\n\"bad,https://example.test,Course\n".as_slice(),
            b"Name,Url,Folder\na\"b,https://example.test,Course\n",
            b"Name,Url,Folder\n\"a\" x,https://example.test,Course\n",
            b"Name,Url,Folder\n\"a\nb\",https://example.test,Course\n",
        ] {
            assert!(decode(bytes, Platform::Windows).is_err());
        }
    }
    #[test]
    fn malformed_headers_fields_encoding_and_duplicate_ids_fail_closed() {
        for bytes in [
            b"name,url,branch,enabled\n".as_slice(),
            b"Name,Url,Folder,Extra\n",
            b"Name,Url,Folder\na,https://example.test,a,extra\n",
            b"Name,Url,Folder\na,https://example.test\n",
            b"Name,Url,Folder\na,https://example.test,a\na,https://example.test,a\n",
            b"Name,Url,Folder\na,https://example.test,../outside\n",
            b"Name,Url,Folder\na,file:///tmp/source,a\n",
            b"Name,Url,Folder\na,https://example.test/a\0b,a\n",
            b"Name,Url,Folder\n\xff,https://example.test,a\n",
        ] {
            assert!(decode(bytes, Platform::Windows).is_err());
        }
    }
    #[test]
    fn runtime_parameters_remain_literal_data_without_claiming_git_validity() {
        let windows = decode(
            b"Name,Url,Folder\nCourse,HTTPS://example.test/a b,Course\n",
            Platform::Windows,
        )
        .unwrap();
        assert_eq!(windows[0].url(), "HTTPS://example.test/a b");
        let linux = decode(
            b"name,url,branch,enabled\nCourse,https://example.test,-option,true\n",
            Platform::Linux,
        )
        .unwrap();
        assert_eq!(linux[0].branch(), Some("-option"));
        assert!(decode(
            b"name,url,branch,enabled\nCourse,HTTPS://example.test,,true\n",
            Platform::Linux
        )
        .is_err());
    }
    #[test]
    fn bytes_and_rows_are_bounded_and_an_empty_header_only_list_is_valid() {
        assert!(decode(&vec![b'x'; MAX_BYTES + 1], Platform::Linux).is_err());
        let mut text = "name,url,branch,enabled\n".to_string();
        for i in 0..MAX_ROWS {
            text.push_str(&format!("Course{i},https://example.test,,false\n"));
        }
        assert!(decode(text.as_bytes(), Platform::Linux).unwrap().is_empty());
        text.push_str("one-more,https://example.test,,false\n");
        assert!(decode(text.as_bytes(), Platform::Linux).is_err());
        assert!(decode(b"", Platform::Windows).is_err());
    }
}
