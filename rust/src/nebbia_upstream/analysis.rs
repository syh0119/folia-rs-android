//! Track-scoped backdrop selection and optional audio analysis supplied by the host.
use crate::lumiere_upstream::core::{BeatEvent, DrumHits, SmartBeat, VocalEnvelope};
use serde_json::Value;

#[derive(Default)]
pub(crate) struct NebbiaInputs {
    /// Folia's nebbiaBehind.ts only opts in to the shared layer for "backdrop".
    pub(crate) backdrop: bool,
    beats: Option<Vec<BeatEvent>>,
    drums: Option<DrumHits>,
    vocal: Option<VocalEnvelope>,
}

fn rows<'a>(value: &'a Value, key: &str, limit: usize) -> Option<&'a Vec<Value>> {
    value
        .get(key)?
        .as_array()
        .filter(|r| !r.is_empty() && r.len() <= limit)
}

fn seconds(v: &Value) -> Option<f64> {
    v.as_f64().filter(|t| t.is_finite() && *t >= 0.)
}
fn db(v: &Value) -> Option<f32> {
    v.as_f64().map(|x| x as f32).filter(|x| x.is_finite())
}
fn strength(v: &Value) -> Option<f32> {
    db(v).filter(|x| (0.0..=1.0).contains(x))
}

impl NebbiaInputs {
    /// Parse once when replacing lyrics. Missing or malformed individual tracks use the unanalysed fallback.
    pub(crate) fn from_payload(payload: &str) -> Self {
        if payload.len() > 8 * 1024 * 1024
            || !payload.trim_start().starts_with('{')
            || !(payload.contains("\"nebbiaAnalysis\"") || payload.contains("\"nebbiaTuning\""))
        {
            return Self::default();
        }
        let Ok(doc) = serde_json::from_str::<Value>(payload) else {
            return Self::default();
        };
        let backdrop = doc["nebbiaTuning"]["behind"].as_str() == Some("backdrop");
        let a = &doc["nebbiaAnalysis"];
        let beats = rows(a, "beats", 65_536).and_then(|items| {
            let mut events = Vec::with_capacity(items.len());
            let mut prev = -1.;
            for row in items {
                let time = seconds(row.get("time")?)?;
                if time < prev {
                    return None;
                }
                prev = time;
                events.push(BeatEvent {
                    time,
                    downbeat: row
                        .get("downbeat")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    rhythmic: row.get("rhythmic").and_then(Value::as_bool),
                    impact: row.get("impact").and_then(strength),
                });
            }
            Some(events)
        });
        let drums = rows(a, "drums", 100_000).and_then(|items| {
            let mut hits = DrumHits::default();
            let mut prev = -1.;
            for row in items {
                let time = seconds(row.get("time")?)?;
                if time < prev {
                    return None;
                }
                prev = time;
                hits.times.push(time);
                hits.strengths.push(strength(row.get("strength")?)?);
                hits.kinds
                    .push(u8::try_from(row.get("kind")?.as_u64()?).ok()?);
            }
            Some(hits)
        });
        let vocal = a.get("vocal").and_then(|v| {
            if v.get("fps")?.as_u64()? != 50 {
                return None;
            }
            let from = u32::try_from(v.get("from")?.as_u64()?).ok()?;
            let levels: Vec<_> = rows(v, "db", 360_000)?
                .iter()
                .map(db)
                .collect::<Option<_>>()?;
            let end = from.checked_add(levels.len() as u32)?;
            let mut onsets = Vec::new();
            if let Some(input) = v.get("onsets") {
                let input = input.as_array()?;
                if input.len() > levels.len() {
                    return None;
                }
                for item in input {
                    let at = u32::try_from(item.as_u64()?).ok()?;
                    if !(from..end).contains(&at) || onsets.last().is_some_and(|last| at <= *last) {
                        return None;
                    }
                    onsets.push(at);
                }
            }
            Some(VocalEnvelope {
                fps: 50,
                from,
                top: db(v.get("top")?)?,
                db: levels,
                onsets,
            })
        });
        Self {
            backdrop,
            beats,
            drums,
            vocal,
        }
    }

    pub(crate) fn at(&self, heard: f64) -> SmartBeat<'_> {
        SmartBeat {
            heard,
            beats: self.beats.as_deref(),
            drums: self.drums.as_ref(),
            vocal: self.vocal.as_ref(),
            // Without analysis the original uses band energy for rain and idle bus sway.
            rain_strength: 1.0,
            bump_strength: f32::from(self.drums.is_some()),
            aqua_strength: [f32::from(self.beats.is_some()); 4],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DOC: &str = r#"{"nebbiaAnalysis":{"beats":[{"time":1.5,"downbeat":true}],
        "drums":[{"time":1.5,"strength":0.75,"kind":0}],
        "vocal":{"fps":50,"from":10,"top":-17,"db":[-50,-18],"onsets":[11]}}}"#;
    #[test]
    fn analysis_is_track_owned_and_uses_seconds_and_absolute_vocal_frames() {
        let a = NebbiaInputs::from_payload(DOC);
        let first = a.at(1.45);
        assert_eq!(first.heard, 1.45);
        assert!(first.beats.unwrap()[0].downbeat);
        assert_eq!(first.drums.unwrap().times, [1.5]);
        assert_eq!(first.vocal.unwrap().onsets, [11]);
        assert!(std::ptr::eq(
            first.drums.unwrap(),
            a.at(1.51).drums.unwrap()
        ));
        assert_eq!(first.vocal.unwrap().db, [-50., -18.]);
    }

    #[test]
    fn bad_analysis_or_ordinary_lyrics_never_make_a_false_beat() {
        for payload in [
            "[00:01] lyric",
            "{}",
            r#"{"nebbiaAnalysis":{"drums":[{"time":1,"strength":2,"kind":0}]}}"#,
        ] {
            let a = NebbiaInputs::from_payload(payload);
            let frame = a.at(12.3);
            assert!(frame.drums.is_none() && frame.beats.is_none() && frame.vocal.is_none());
            assert_eq!(frame.bump_strength, 0.);
            assert_eq!(frame.rain_strength, 1.);
        }
        let a = NebbiaInputs::from_payload(&DOC.replace("[11]", "[5]"));
        assert!(a.at(1.).vocal.is_none());
        assert!(a.at(1.).drums.is_some());
    }

    #[test]
    fn real_kick_fires_once_not_on_paused_redraw_or_backward_seek() {
        let a = NebbiaInputs::from_payload(DOC);
        let colors =
            super::super::palette::palette(&crate::lumiere_upstream::core::Theme::MIDNIGHT, false);
        let values = super::super::tuning::Values::default();
        let mut motion = super::super::beats::Motion::default();
        let mut clock = super::super::SceneClock::default();
        let mut step = |t, paused| {
            clock.tick(1. / 60., paused);
            motion
                .step(a.at(t), clock, [540., 960.], &values, &colors, paused)
                .drops
        };
        let before = step(1.45, false);
        let after = step(1.51, false);
        assert!(after.driven && after.trigger > 0. && after.serial > before.serial);
        assert_eq!(step(1.51, true).serial, after.serial);
        assert_eq!(step(1.45, true).serial, after.serial);
        assert_eq!(step(1.55, true).serial, after.serial);
        assert_eq!(step(1.57, false).serial, after.serial);
        assert_eq!(step(9.0, false).serial, after.serial);
    }
}
