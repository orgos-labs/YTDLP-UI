//! Checks pasted cookies before yt-dlp sees them.
//!
//! Adapted from `normalize_netscape_cookie_file` in imsyy/yt-dlp-gui (MIT, Copyright (c) 2026 imsyy).

const HEADER: &str = "# Netscape HTTP Cookie File";

pub fn tidy(text: &str) -> Result<String, String> {
    let mut lines = vec![HEADER.to_string()];
    for (number, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        if line.trim().is_empty() || (line.starts_with('#') && !line.starts_with("#HttpOnly_")) {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        let flag = |i: usize| matches!(f[i], "TRUE" | "FALSE");
        let good = f.len() == 7 && !f[0].is_empty() && flag(1) && f[2].starts_with('/') && flag(3)
            && f[4].parse::<f64>().is_ok() && !f[5].is_empty();
        if !good {
            return Err(format!("Line {} isn't a cookie. Export them again in the \"Netscape\" or \"cookies.txt\" format.", number + 1));
        }
        lines.push(line.into());
    }
    if lines.len() == 1 {
        return Err("There are no cookies in this text.".into());
    }
    lines.push(String::new());
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::tidy;

    #[test]
    fn keeps_cookies_and_adds_the_header() {
        let line = ".a.com\tTRUE\t/\tTRUE\t0\tid\tvalue";
        let http_only = "#HttpOnly_.a.com\tTRUE\t/\tFALSE\t1799999999\tsid\t";
        assert_eq!(tidy(&format!("# note\r\n{line}\r\n\r\n{http_only}")).unwrap(), format!("# Netscape HTTP Cookie File\n{line}\n{http_only}\n"));
    }

    #[test]
    fn explains_what_is_wrong() {
        assert!(tidy("a=b; c=d").unwrap_err().starts_with("Line 1"));
        assert!(tidy("# Netscape HTTP Cookie File\n").unwrap_err().contains("no cookies"));
    }
}
