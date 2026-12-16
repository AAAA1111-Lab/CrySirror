// SPDX-License-Identifier: MPL-2.0
//! AudioModule MovieTexture assets publish frames under their own texture
//! identity. The AudioClip is a separate serialized reference; Play doesn't
//! create an AudioSource or play it twice.
use super::*;
const TY: &str = "UnityEngine.MovieTexture";
pub(crate) struct Movie {
    track: Track,
    playing: bool,
    looping: bool,
    ended: bool,
}
impl Movie {
    fn open(bytes: Vec<u8>, looping: bool) -> R<Self> {
        let track =
            Track::open(bytes).map_err(|err| host(format!("MovieTexture decode: {err}")))?;
        Ok(Self {
            track,
            playing: false,
            looping,
            ended: false,
        })
    }
    fn stop(&mut self) -> R<()> {
        self.track.rewind().map_err(|err| host(err.to_string()))?;
        self.playing = false;
        self.ended = false;
        Ok(())
    }
    fn advance(&mut self, delta: f64) -> R<()> {
        if !self.playing {
            return Ok(());
        }
        let t = &mut self.track;
        t.time += delta;
        t.catch_up(true).map_err(|err| host(err.to_string()))?;
        if t.next.is_none()
            && let Some(end) = t.duration
            && t.time >= end
        {
            if self.looping {
                let pos = t.time % end.max(1.);
                t.rewind().map_err(|err| host(err.to_string()))?;
                t.time = pos;
                t.catch_up(true).map_err(|err| host(err.to_string()))?;
            } else {
                self.playing = false;
                self.ended = true;
            }
        }
        Ok(())
    }
}
fn publish(g: &mut crate::native::gfx::Gfx, id: i32) {
    let t = &mut g.movies.get_mut(&id).unwrap().track;
    if !t.dirty {
        return;
    }
    let frame = &t.frame;
    let (width, height, rgba) = (frame.width, frame.height, Arc::from(frame.rgba.as_slice()));
    t.dirty = false;
    g.texture_updated(id);
    let revision = g.revision();
    g.textures.insert(
        id,
        Pixels {
            width,
            height,
            rgba,
            revision,
        },
    );
}
pub(crate) fn advance_movies(e: &Engine) -> R<()> {
    let delta = f64::from(e.clock()?.delta) * 1000.;
    let mut g = e.gfx()?;
    if g.movies.is_empty() {
        return Ok(());
    }
    let ids = g
        .movies
        .iter()
        .filter_map(|(&id, m)| m.playing.then_some(id))
        .collect::<Vec<_>>();
    for id in ids {
        g.movies.get_mut(&id).unwrap().advance(delta)?;
        publish(&mut g, id);
    }
    Ok(())
}
fn prepare(e: &Engine, id: i32) -> R<bool> {
    if e.gfx()?.movies.contains_key(&id) {
        return Ok(true);
    }
    let (data, looping) = props::with_fields(e, id, |f, _| {
        let data = match f.get("m_MovieData") {
            Some(managed::Value::Bytes(v)) => Some(v.clone()),
            _ => None,
        };
        (data, f.bool("m_Loop").unwrap_or(false))
    })?;
    let Some(bytes) = data.filter(|b| !b.is_empty()) else {
        return Ok(false);
    };
    let m = Movie::open(bytes, looping)?;
    let mut g = e.gfx()?;
    g.movies.insert(id, m);
    publish(&mut g, id);
    Ok(true)
}
pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    on(vm, e, TY, &["get_audioClip"], 0, false, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let clip = props::object_id(e, vm, id, "m_AudioClip")?;
        Ok(Some(e.world()?.wrapper_opt(clip)))
    });
    on(vm, e, TY, &["set_loop"], 1, false, |e, _, a| {
        let id = e.world()?.id(&a[0])?;
        let flag = bool_arg(&a[1])?;
        props::update_fields(e, id, |f| {
            props::set_field(f, "m_Loop", managed::Value::Bool(flag))
        })?;
        if let Some(m) = e.gfx()?.movies.get_mut(&id) {
            m.looping = flag;
        }
        Ok(None)
    });
    on(vm, e, TY, &["get_loop"], 0, false, |e, _, a| {
        let id = e.world()?.id(&a[0])?;
        Ok(boolean(props::with_fields(e, id, |f, _| {
            f.bool("m_Loop").unwrap_or(false)
        })?))
    });
    on(vm, e, TY, &["get_isReadyToPlay"], 0, false, |e, _, a| {
        let id = e.world()?.id(&a[0])?;
        Ok(boolean(prepare(e, id)?))
    });
    on(vm, e, TY, &["get_isPlaying"], 0, false, |e, _, a| {
        let id = e.world()?.id(&a[0])?;
        Ok(boolean(e.gfx()?.movies.get(&id).is_some_and(|m| m.playing)))
    });
    on(vm, e, TY, &["get_duration"], 0, false, |e, _, a| {
        let id = e.world()?.id(&a[0])?;
        if !prepare(e, id)? {
            return Err(host("MovieTexture has no embedded data"));
        }
        let ms = e.gfx()?.movies[&id]
            .track
            .duration
            .ok_or_else(|| host("MovieTexture duration unavailable"))?;
        Ok(Some(Value::F32((ms / 1000.) as f32)))
    });
    for (action, name) in [
        "INTERNAL_CALL_Play",
        "INTERNAL_CALL_Stop",
        "INTERNAL_CALL_Pause",
    ]
    .into_iter()
    .enumerate()
    {
        on(vm, e, TY, &[name], 1, true, move |e, _, a| {
            let id = e.world()?.id(&a[0])?;
            if !prepare(e, id)? {
                return Err(host("MovieTexture has no embedded data"));
            }
            let mut g = e.gfx()?;
            let m = g.movies.get_mut(&id).unwrap();
            match action {
                0 => {
                    if m.ended {
                        m.stop()?;
                    }
                    m.playing = true
                }
                1 => m.stop()?,
                _ => m.playing = false,
            }
            publish(&mut g, id);
            Ok(None)
        });
    }
}
#[test]
#[ignore = "requires synthetic video"]
fn movie_playback() -> anyhow::Result<()> {
    let bytes = std::fs::read(std::env::var_os("UNITY_VP8_PROBE").unwrap())?;
    let mut m = Movie::open(bytes, false)?;
    let first = m.track.frame.rgba.clone();
    m.playing = true;
    m.advance(10000.)?;
    assert!(m.ended && !m.playing);
    assert_ne!(first, m.track.frame.rgba);
    m.stop()?;
    assert_eq!(m.track.index, 0);
    assert_eq!(m.track.frame.rgba, first);
    m.looping = true;
    m.playing = true;
    let end = m.track.duration.unwrap();
    m.advance(end + 1.)?;
    assert!(m.playing);
    assert_eq!(m.track.time, 1.);
    m.playing = false;
    m.advance(100.)?;
    assert_eq!(m.track.time, 1.);
    Ok(())
}
