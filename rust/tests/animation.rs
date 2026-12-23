#![allow(dead_code)]
#[path = "../src/lyrics.rs"] mod lyrics;
#[path = "../src/analyser.rs"] mod analyser;
#[path = "../src/nebbia_upstream/strokes.rs"] mod strokes;
#[path = "../src/backgrounds_upstream/drift.rs"] mod drift;
#[path = "../src/sonnet_upstream/motion.rs"] mod motion;
#[path = "../src/sonnet_upstream/program.rs"] mod program;

use lyrics::build_song_from_lrc as song;

#[test]
fn soda_word_times_and_translation_survive() {
    let data = r#"{"wordTimed":true,"lines":[{"t":100,"d":420,"x":"风雨","tr":"rain","w":[{"t":100,"d":60,"durationMs":35,"x":"风"},{"t":135,"d":385,"x":"雨"}]}]}"#;
    let parsed = song(data, 8000).unwrap();
    assert_eq!(parsed.source.lines[0].translation.as_deref(), Some("rain"));
    assert!((parsed.source.lines[0].words[0].end - 0.135).abs() < 1e-9);
    assert!((parsed.source.lines[0].words[1].start - 0.135).abs() < 1e-9);
    assert_eq!(parsed.duration, 8.0);
    assert!(!program::build_program(&parsed,"song").paragraphs.is_empty());
    assert_ne!(parsed.revision, song(data, 8000).unwrap().revision);
}

#[test]
fn timestamps_survive_multiple_formats() {
    for data in ["[00:01.00]<00:01.00>风<00:01.23>雨<00:02.00>",
        "[1000,1000](1000,230,0)风(1230,770,0)雨",
        "[1000,1000]<0,230,0>风<230,770,0>雨",
        "[1000,1000]风(1000,230)雨(1230,770)"] {
        let parsed = song(data, 8000).unwrap();
        assert!(parsed.source.word_timed, "{data}");
        assert!((parsed.source.lines[0].words[1].start-1.23).abs()<1e-5,"{data}");
    }
}

#[test]
fn upstream_repetition_replaces_fixed_chorus_cycle() {
    let s = song("[00:01.00]这阵风\n[00:03.00]深海\n[00:05.00]这阵风",8000).unwrap();
    assert!(!s.source.word_timed);
    assert!(s.source.lines[0].is_chorus);
    assert!(!s.source.lines[1].is_chorus);
    assert!(song("invalid",0).is_none());
}

#[test]
fn ink_and_monet() {
    let ink = strokes::load_default().unwrap();
    assert_eq!(ink[&'中'].len(),4);
    assert!(ink.contains_key(&'雨'));
    let drift = drift::Drift::default();
    assert_eq!(drift.at(0.0,0.5),drift.at(240.0,0.5));
    assert_ne!(drift.at(0.0,0.5),drift.at(90.0,0.5));
}

#[test]
fn pcm_drives_bass_and_reset_clears_it() {
    let (mut producer,mut analyser)=analyser::Analyser::pair();
    let pcm: Vec<f32>=(0..2048).map(|i| (std::f32::consts::TAU*4.0*i as f32/2048.0).sin()).collect();
    analyser::push_samples(&mut producer,&pcm);
    let f=analyser.frame(true,0.0);
    assert!(f.has_spectrum && f.bass > f.treble && f.power > 0.0);
    analyser.reset();
    assert_eq!(analyser.frame(true,1.0).bass,0.0);
}

#[test]
fn soda_line_only_words_keep_graphemes_and_vocalists() {
    let data = r#"{"lines":[
        {"t":4000,"d":1100,"x":"Hello","w":[{"x":"Hel","t":4000,"d":120},{"x":"lo","t":4120,"d":980}]},
        {"t":100,"d":3000,"x":"Don't stop 风雨","agentId":" singer-a "}
    ]}"#;
    let parsed = song(data, 6000).unwrap();
    let first = &parsed.source.lines[0];
    assert_eq!(first.agent_id.as_deref(), Some("singer-a"));
    let names: Vec<_> = first.words.iter().map(|word| word.text.as_str()).collect();
    assert_eq!(names, ["Don't", "stop", "风", "雨"]);
    assert!(first.words[0].end < first.words[1].start);
    assert!((first.words.last().unwrap().end - first.end).abs() < 1e-6);
    let second = &parsed.source.lines[1];
    assert_eq!(second.words.len(), 2, "Never regroup a timed Latin syllable");
    assert_eq!(second.words[0].text, "Hel");
    assert!((second.words[1].start - 4.120).abs() < 1e-6);
}
