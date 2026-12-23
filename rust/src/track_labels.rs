//! Fill missing lyric metadata from the already-existing NativeBridge arguments.
use crate::lyrics::LyricSong;

impl LyricSong {
    pub(crate) fn fill_track_labels(&mut self, title: &str, artist: &str) {
        fn fill(slot: &mut Option<String>, fallback: &str) {
            if slot.as_deref().is_none_or(|value| value.trim().is_empty()) {
                *slot = (!fallback.trim().is_empty()).then(|| fallback.trim().to_owned());
            }
        }
        fill(&mut self.source.title, title);
        fill(&mut self.source.artist, artist);
    }
}

#[cfg(test)]
mod tests {
    use crate::lyrics::build_song_from_lrc;

    #[test]
    fn untagged_lrc_uses_real_host_labels_without_inventing_an_artist() {
        let mut song = build_song_from_lrc("[00:01.00]First", 5000).unwrap();
        song.fill_track_labels(" Track ", " ");
        assert_eq!(song.source.title.as_deref(), Some("Track"));
        assert_eq!(song.source.artist, None);
    }

    #[test]
    fn tagged_document_keeps_its_actual_metadata_and_fills_only_blanks() {
        let json = r#"{"title":"Original","artist":" ","lines":[{"t":10,"d":1000,"x":"Hi"}]}"#;
        let mut song = build_song_from_lrc(json, 5000).unwrap();
        song.fill_track_labels("Other", "Artist");
        assert_eq!(song.source.title.as_deref(), Some("Original"));
        assert_eq!(song.source.artist.as_deref(), Some("Artist"));
    }
}
