//! Folia wordColoring.ts. Priority uses UTF-16 length. Byte offsets preserve
//! overlap and ordering because both inputs share the displayed UTF-8 text.
use crate::stage::token_cjk;
use glam::{Vec3, vec3};
use unicode_segmentation::UnicodeSegmentation;
pub(crate) fn colors(s: &str, rules: &[(String, String)], default: Vec3) -> Vec<Vec3> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut ranges = vec![];
    for (target, color) in rules {
        let target = target.trim();
        if target.is_empty() {
            continue;
        }
        let Some(c) = crate::lumiere_upstream::core::parse_color(color) else {
            continue;
        };
        let col = vec3(c.r as f32, c.g as f32, c.b as f32) / 255.;
        if token_cjk(target) {
            for (i, _) in s.match_indices(target) {
                ranges.push((target.encode_utf16().count(), i, i + target.len(), col));
            }
        } else {
            let keys: Vec<String> = target
                .split_whitespace()
                .map(|t| t.to_lowercase().chars().filter(|&c| word(c)).collect())
                .collect();
            let rank = keys.iter().map(String::len).max().unwrap_or(0);
            let mut pos = 0;
            for part in s.split_inclusive(|c| !word(c)) {
                let token = part.trim_end_matches(|c| !word(c));
                if !token.is_empty() && keys.iter().any(|k| k.eq_ignore_ascii_case(token)) {
                    ranges.push((rank, pos, pos + token.len(), col));
                }
                pos += part.len();
            }
        }
    }
    ranges.sort_by_key(|v| (std::cmp::Reverse(v.0), v.1, v.2));
    let mut used = vec![None; s.len()];
    for (_, a, b, c) in ranges {
        if used[a..b].iter().all(Option::is_none) {
            used[a..b].fill(Some(c));
        }
    }
    s.grapheme_indices(true)
        .map(|(i, g)| {
            used[i..i + g.len()]
                .iter()
                .flatten()
                .next()
                .copied()
                .unwrap_or(default)
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::rgb;
    #[test]
    fn range_priority() {
        let rules = [
            ("风".into(), "#ff0000".into()),
            ("晚风".into(), "#00ff00".into()),
            ("go".into(), "#0000ff".into()),
        ];
        let c = colors("👩‍💻晚风风 GO!", &rules, Vec3::ZERO);
        assert_eq!(c, [0, 0xff00, 0xff00, 0xff0000, 0, 0xff, 0xff, 0].map(rgb));
    }
}
