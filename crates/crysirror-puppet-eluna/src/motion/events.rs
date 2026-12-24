// SPDX-License-Identifier: MPL-2.0
//! krkr2-k2 7149e207 RuntimeSupport.cpp scanLayerActions and
//! PlayerFrameProgress.cpp dispatchPendingMotionEvents. Index on the model
//! worker. The owner receives only immutable values for the crossed interval.
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum MotionEvent {
    Action { action: Arc<str>, layer: Arc<str> },
    Sync,
}
#[derive(Clone)]
struct Mark {
    tick: f64,
    event: MotionEvent,
}
#[derive(Default)]
pub(super) struct Events(BTreeMap<String, BTreeMap<String, Vec<Mark>>>);
fn layers(v: &PsbValue, marks: &mut Vec<Mark>, left: &mut usize) -> Result<()> {
    let Some(children) = v
        .field("children")
        .or_else(|| v.field("layer"))
        .and_then(PsbValue::as_list)
    else {
        return Ok(());
    };
    for layer in children {
        let label = ["label", "name", "id"]
            .into_iter()
            .find_map(|k| layer.field_str(k))
            .unwrap_or_default();
        let mut shared = None::<Arc<str>>;
        for f in layer
            .field("frameList")
            .and_then(PsbValue::as_list)
            .unwrap_or_default()
        {
            let Some(content) = f.field("content") else {
                continue;
            };
            let action = content
                .field_str("action")
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    if content.field_i64("mask").is_some_and(|m| m & 0x40000 == 0) {
                        None
                    } else {
                        content.field_str("act").filter(|s| !s.is_empty())
                    }
                });
            let sync = match content.field("sync") {
                Some(PsbValue::Bool(b)) => *b,
                Some(v) => v.as_f32().is_some_and(|n| n != 0.),
                None => false,
            };
            if action.is_none() && !sync {
                continue;
            }
            let tick = match f.field("time") {
                Some(PsbValue::Double(t)) => *t,
                Some(n) => f64::from(n.as_f32().context("invalid motion event time")?),
                None => bail!("missing motion event time"),
            };
            ensure!(tick.is_finite(), "nonfinite motion event time");
            *left = left
                .checked_sub(usize::from(action.is_some()) + usize::from(sync))
                .context("motion event limit")?;
            if let Some(action) = action {
                ensure!(
                    action.len() <= 65536 && label.len() <= 65536,
                    "motion event text limit"
                );
                let layer = shared.get_or_insert_with(|| Arc::from(label)).clone();
                marks.push(Mark {
                    tick,
                    event: MotionEvent::Action {
                        action: Arc::from(action),
                        layer,
                    },
                });
            }
            if sync {
                marks.push(Mark {
                    tick,
                    event: MotionEvent::Sync,
                })
            }
        }
        layers(layer, marks, left)?;
    }
    Ok(())
}
impl Events {
    pub(super) fn index(root: &PsbValue) -> Result<Self> {
        let mut result = Self::default();
        let mut left = 65536usize;
        for (name, object) in root
            .field("object")
            .and_then(PsbValue::as_object)
            .unwrap_or_default()
        {
            for (motion, clip) in object
                .field("motion")
                .and_then(PsbValue::as_object)
                .unwrap_or_default()
            {
                let mut marks = Vec::new();
                layers(clip, &mut marks, &mut left)?;
                if !marks.is_empty() {
                    marks.sort_by(|a, b| a.tick.total_cmp(&b.tick));
                    result
                        .0
                        .entry(name.clone())
                        .or_default()
                        .insert(motion.clone(), marks);
                }
            }
        }
        Ok(result)
    }
}

fn crossed(marks: &[Mark], clock: &MotionClock, delta: f64) -> Result<Vec<MotionEvent>> {
    let mut out = vec![];
    if marks.is_empty() || !clock.playing || delta <= 0. {
        return Ok(out);
    }
    let mut emit = |start: f64, end: f64, inclusive: bool, repeats: f64| -> Result<()> {
        let lo = marks.partition_point(|m| {
            if inclusive {
                m.tick < start
            } else {
                m.tick <= start
            }
        });
        let hi = marks.partition_point(|m| m.tick <= end);
        if hi <= lo || repeats <= 0. {
            return Ok(());
        }
        ensure!(
            repeats * (hi - lo) as f64 <= (4096 - out.len()) as f64,
            "motion event delivery limit"
        );
        for _ in 0..repeats as usize {
            out.extend(marks[lo..hi].iter().map(|m| m.event.clone()));
        }
        Ok(())
    };
    let end = clock.tick + delta;
    let duration = clock.timing.duration;
    emit(
        clock.tick,
        if duration > 0. {
            end.min(duration)
        } else {
            end
        },
        false,
        1.,
    )?;
    if let Some(start) = clock.timing.loop_start
        && end >= duration
    {
        let span = duration - start;
        ensure!(span > 0., "invalid motion event loop");
        let remaining = end - duration;
        emit(start, duration, true, (remaining / span).floor())?;
        emit(start, start + remaining % span, true, 1.)?;
    }
    Ok(out)
}
impl MotionModel {
    /// Advance the clock only after validating the complete delivery batch.
    pub fn advance_with_events(
        &self,
        object: &str,
        animation: &str,
        clock: &mut MotionClock,
        ms: f64,
    ) -> Result<(bool, Vec<MotionEvent>)> {
        let delta = ms * 0.06 * clock.speed;
        ensure!(
            delta.is_finite() && (clock.tick + delta).is_finite(),
            "motion event time overflow"
        );
        let mut next = clock.clone();
        let finished = next.advance_ms(ms)?;
        let marks = self
            .events
            .0
            .get(object)
            .and_then(|o| o.get(animation))
            .map(Vec::as_slice)
            .unwrap_or_default();
        let batch = crossed(marks, clock, delta)?;
        *clock = next;
        Ok((finished, batch))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn event_boundaries_wrap_and_respect_the_batch_limit() -> Result<()> {
        let mut c = MotionClock::new(MotionTiming {
            duration: 10.,
            loop_start: Some(3.),
        });
        c.tick = 8.;
        let marks = [3., 8., 10.].map(|tick| Mark {
            tick,
            event: MotionEvent::Sync,
        });
        assert_eq!(crossed(&marks, &c, 0.)?.len(), 0);
        assert_eq!(crossed(&marks, &c, 2.)?.len(), 2);
        assert_eq!(crossed(&marks, &c, 9.)?.len(), 5);
        assert!(crossed(&marks, &c, 50000.).is_err());
        Ok(())
    }
}
