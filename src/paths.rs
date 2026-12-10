//! Path and text helpers shared by the three features.

/// Normalize a path for use as a cache key (Windows drive case, separators, trailing slash).
pub fn normalize(path: &str) -> String {
    let mut s = path.replace('\\', "/");
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_uppercase() {
        s.replace_range(0..1, &(bytes[0] as char).to_ascii_lowercase().to_string());
    }
    while s.contains("//") {
        s = s.replace("//", "/");
    }
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    s
}

/// Convert an absolute path to one relative to the project root (`document` needs relative paths).
pub fn relative_to(project_root: &str, path: &str) -> Option<String> {
    let root = normalize(project_root);
    let path = normalize(path);
    let prefix = format!("{}/", root.trim_end_matches('/'));
    path.strip_prefix(&prefix).map(str::to_owned)
}

/// UTF-16 length of a 0-based document line (editor columns are UTF-16 code units).
pub fn line_utf16_len(text: &str, line: u32) -> u32 {
    text.split('\n')
        .nth(line as usize)
        .unwrap_or("")
        .trim_end_matches('\r')
        .chars()
        .map(|c| c.len_utf16() as u32)
        .sum()
}

/// Keep a one-line label short enough for an editor decoration.
pub fn truncate(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push('…');
    }
    out
}

/// Unix seconds -> `YYYY-MM-DD` (UTC), without a date crate.
pub fn format_date(timestamp: i64) -> String {
    let days = timestamp.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!("{:04}-{:02}-{:02}", year, month, day)
}

// Howard Hinnant's civil_from_days algorithm.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    (year + if month <= 2 { 1 } else { 0 }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_windows_paths() {
        assert_eq!(normalize("D:\\Workspace\\Foo\\"), "d:/Workspace/Foo");
        assert_eq!(normalize("d:/workspace//foo"), "d:/workspace/foo");
    }

    #[test]
    fn makes_project_relative_path() {
        assert_eq!(
            relative_to("D:\\workspace\\fms-adapter", "d:/workspace/fms-adapter/order-adapter/src/A.java"),
            Some("order-adapter/src/A.java".to_owned())
        );
        assert_eq!(relative_to("/p", "/q/a.txt"), None);
    }

    #[test]
    fn counts_utf16_columns() {
        assert_eq!(line_utf16_len("abc😀\nxyz", 0), 5);
        assert_eq!(line_utf16_len("abc😀\r\nxyz", 1), 3);
        assert_eq!(line_utf16_len("abc", 7), 0);
    }

    #[test]
    fn formats_epoch_and_known_date() {
        assert_eq!(format_date(0), "1970-01-01");
        assert_eq!(format_date(1_763_628_800), "2025-11-20");
    }

    #[test]
    fn truncates_long_summary() {
        assert_eq!(truncate("short", 80), "short");
        assert_eq!(truncate("abcdef", 3), "abc…");
    }
}
