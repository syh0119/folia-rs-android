//! The ICU4X word iterator takes the longest dictionary prefix. For Han text
//! the same dictionary also provides costs for choosing a whole sequence.
//! Keep the iterator's boundaries for other scripts and mixed-script words.

use folia_lyrics::WordSpan;
use icu_provider::prelude::*;
use icu_segmenter::provider::{Baked, DictionaryBreakData, SegmenterDictionaryAutoV2};
use std::{ops::Range, sync::LazyLock};

static DICTIONARY: LazyLock<Option<&'static DictionaryBreakData<'static>>> = LazyLock::new(|| {
    let attributes = DataMarkerAttributes::from_str_or_panic("cjdict");
    DataProvider::<SegmenterDictionaryAutoV2>::load(
        &Baked,
        DataRequest {
            id: DataIdentifierBorrowed::for_marker_attributes(attributes),
            metadata: Default::default(),
        },
    )
    .ok()?
    .payload
    .get_static()
});

pub(super) fn word_spans(text: &str, ranges: &[Range<usize>]) -> Vec<WordSpan> {
    let spans = folia_lyrics::word_spans(text);
    if !text.chars().any(super::is_han) || spans.last().map(|s| s.end) != Some(ranges.len()) {
        return spans;
    }
    let Some(DictionaryBreakData::Char16Trie(trie)) = *DICTIONARY else {
        return spans;
    };
    let plain_han = |s: &WordSpan| {
        !s.blank && ranges[s.start..s.end].iter().all(|r| {
            let mut chars = text[r.clone()].chars();
            chars.next().is_some_and(super::is_han) && chars.next().is_none()
        })
    };
    let mut result = Vec::with_capacity(spans.len());
    let mut iter = spans.into_iter().peekable();
    while let Some(first) = iter.next() {
        if !plain_han(&first) {
            result.push(first);
            continue;
        }
        let mut end = first.end;
        while let Some(next) = iter.next_if(plain_han) {
            end = next.end;
        }
        let start = first.start;
        let n = end - start;
        // Nodes are grapheme boundaries. Each dictionary match is an edge
        // whose weight is the stored cost. Unknown characters still advance.
        let mut best = vec![(u64::MAX, 0); n + 1];
        best[0] = (0, 0);
        for i in 0..n {
            let mut cursor = trie.cursor();
            for (j, range) in ranges[start + i..end].iter().enumerate() {
                cursor.step(text[range.clone()].chars().next().unwrap());
                let cost = cursor.value().map(|v| v as u64).or_else(|| (j == 0).then_some(255));
                let to = i + j + 1;
                if let Some(cost) = cost {
                    let total = best[i].0 + cost;
                    if total < best[to].0 {
                        best[to] = (total, i);
                    }
                }
                if cursor.is_empty() {
                    break;
                }
            }
        }
        let mark = result.len();
        let mut to = n;
        while to > 0 {
            let from = best[to].1;
            result.push(WordSpan { start: start + from, end: start + to, blank: false });
            to = from;
        }
        result[mark..].reverse();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_the_lowest_cost_path_without_swallowing_the_next_word() {
        let text = "研究生命起源，城市里的红绿灯";
        let ranges = folia_lyrics::graphemes(text);
        let words: Vec<_> = word_spans(text, &ranges).into_iter().map(|s| {
            &text[ranges[s.start].start..ranges[s.end - 1].end]
        }).collect();
        assert_eq!(words, ["研究", "生命", "起源", "，", "城市", "里", "的", "红绿灯"]);
    }

    #[test]
    fn keeps_non_han_words_and_combining_clusters_intact() {
        for text in ["", "e\u{301} 👩‍🚀 3.14", "かたかな", "漢\u{e0100} 🐚 𠮷", "a—b !"] {
            let ranges = folia_lyrics::graphemes(text);
            assert_eq!(word_spans(text, &ranges), folia_lyrics::word_spans(text));
        }
    }
}
