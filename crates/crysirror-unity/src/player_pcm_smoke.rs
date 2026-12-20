// SPDX-License-Identifier: MPL-2.0
use super::*;
use crysirror_core::service::buttons;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[test]
#[ignore = "requires authored format-22 PCM fixture and original Unity 6 releases"]
fn unity6_audio_source_reaches_host_mixed_pcm_then_stops() -> Result<()> {
    let fixture =
        PathBuf::from(std::env::var_os("UNITY_PCM_FIXTURE").context("UNITY_PCM_FIXTURE")?);
    let state = PathBuf::from(std::env::var_os("UNITY_PCM_STATE").context("UNITY_PCM_STATE")?);
    std::fs::create_dir(&state).context("fresh PCM fixture state required")?;
    let project = serde_json::from_value(serde_json::json!({
        "schema":2, "name":"unity6-real-pcm", "content_revision":"1", "assets":"game",
        "canvas":[1280,720],
        "clients":[{"name":"game","adapter":"unity","game":"pcm-fixture",
                    "config":{"data_dir":"Smoke_Data","backend":"mono","canvas":[1280,720]}}]
    }))?;
    let mut registry = crysirror_runtime::AdapterRegistry::default();
    register(&mut registry)?;
    let mut runtime =
        crysirror_runtime::runtime::Runtime::with_asset_root(project, &fixture, &state, registry)?;
    let until = Instant::now() + Duration::from_secs(15);
    while runtime.poll_vm_preparations()? {
        ensure!(
            Instant::now() < until,
            "Audio fixture preparation timed out"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    runtime.tick(16, InputFrame::default())?;
    ensure!(
        runtime
            .host
            .take_pcm_output()
            .iter()
            .all(|&p| p == [0.0; 2])
    );
    ensure!(!runtime.host.channel_audio.is_playing(1, 1));

    let press = |mask| InputFrame {
        buttons_down: mask,
        buttons_pressed: mask,
        ..Default::default()
    };
    runtime.tick(16, press(buttons::ENTER))?;
    let first = first_pcm_block(&mut runtime, 1)?;
    runtime.tick(16, InputFrame::default())?;
    let tail = runtime.host.take_pcm_output();
    ensure!(
        tail.len() == 768 && tail.iter().any(|p| p[0].abs() == 0.0625),
        "the host must advance into the quieter part of the asset"
    );
    runtime.tick(16, press(buttons::ESCAPE))?;
    assert_silent(&mut runtime, 1)?;
    runtime.tick(16, InputFrame::default())?;
    assert_silent(&mut runtime, 1)?;

    runtime.tick(16, press(buttons::SPACE))?;
    for frame in 0..=6 {
        assert_silent(&mut runtime, 2)?;
        if frame < 6 {
            runtime.tick(16, InputFrame::default())?;
        }
    }
    // At this 16ms granularity there cannot be any sound in the first 96ms
    // after the 100ms Play(4410) request. Next, require replay from the start.
    let replay = first_pcm_block(&mut runtime, 2)?;
    ensure!(
        first == replay,
        "AudioSource.Stop did not rewind the mixer source"
    );
    runtime.tick(16, press(buttons::ESCAPE))?;
    assert_silent(&mut runtime, 2)?;
    runtime.tick(16, InputFrame::default())?;
    assert_silent(&mut runtime, 2)?;
    let hash = first
        .iter()
        .flatten()
        .flat_map(|x| x.to_le_bytes())
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        });
    let logs = runtime.host.log_snapshot(ClientId(1))?;
    let trace = logs
        .records
        .iter()
        .flat_map(|r| r.message.lines())
        .collect::<Vec<_>>();
    let markers = trace
        .iter()
        .filter_map(|l| l.strip_prefix("CRYS-PCM:"))
        .collect::<Vec<_>>();
    ensure!(
        markers
            == [
                "init.before",
                "awake",
                "enable",
                "init.after",
                "start",
                "play",
                "stop",
                "delay.100ms",
                "stop"
            ],
        "{trace:#?}"
    );
    println!(
        "mixed-pcm: {} exact stereo frames, peak=0.125, checksum={hash:016x}; silent through 96ms of delay, exact re-play then mixer stop; {}",
        first.len(),
        markers.join(" → ")
    );
    Ok(())
}

fn assert_silent(runtime: &mut crysirror_runtime::runtime::Runtime, channel: u32) -> Result<()> {
    let block = runtime.host.take_pcm_output();
    ensure!(
        !block.is_empty() && block.iter().all(|&p| p == [0.0; 2]),
        "expected real silent mixer block on channel {channel}"
    );
    ensure!(!runtime.host.channel_audio.is_playing(1, channel));
    Ok(())
}

fn first_pcm_block(
    runtime: &mut crysirror_runtime::runtime::Runtime,
    channel: u32,
) -> Result<Vec<[f32; 2]>> {
    let mut pcm = runtime.host.take_pcm_output();
    let until = Instant::now() + Duration::from_secs(3);
    while pcm.iter().all(|&p| p == [0.0; 2]) {
        ensure!(
            Instant::now() < until,
            "nonzero source PCM never reached the host mixer"
        );
        std::thread::sleep(Duration::from_millis(2));
        runtime.tick(16, InputFrame::default())?;
        pcm = runtime.host.take_pcm_output();
    }
    ensure!(runtime.host.channel_audio.is_playing(1, channel));
    ensure!(pcm.len() == 768, "expected 16ms at 48 kHz: {}", pcm.len());
    for (i, frame) in pcm.iter().enumerate() {
        let value = if i % 4 < 2 { 0.125 } else { -0.125 };
        ensure!(
            *frame == [value, value],
            "unexpected first block frame {i}: {frame:?}"
        );
    }
    Ok(pcm)
}

#[test]
#[ignore = "requires authored pause/resume PCM fixture with exact original Mono assemblies"]
fn recent_mono_audio_source_pause_resumes_at_the_original_sample() -> Result<()> {
    let fixture = PathBuf::from(
        std::env::var_os("UNITY_PAUSE_PCM_FIXTURE").context("UNITY_PAUSE_PCM_FIXTURE")?,
    );
    let state =
        PathBuf::from(std::env::var_os("UNITY_PAUSE_PCM_STATE").context("UNITY_PAUSE_PCM_STATE")?);
    std::fs::create_dir(&state).context("fresh pause fixture state required")?;
    let project = serde_json::from_value(serde_json::json!({
        "schema":2, "name":"unity-mono-pause-pcm", "content_revision":"1", "assets":"game",
        "canvas":[1280,720],
        "clients":[{"name":"game","adapter":"unity","game":"pause-fixture",
                    "config":{"data_dir":"Smoke_Data","backend":"mono","canvas":[1280,720]}}]
    }))?;
    let mut registry = crysirror_runtime::AdapterRegistry::default();
    register(&mut registry)?;
    let mut runtime =
        crysirror_runtime::runtime::Runtime::with_asset_root(project, &fixture, &state, registry)?;
    let until = Instant::now() + Duration::from_secs(15);
    while runtime.poll_vm_preparations()? {
        ensure!(
            Instant::now() < until,
            "pause fixture preparation timed out"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    runtime.tick(16, InputFrame::default())?;
    runtime.host.take_pcm_output();
    let press = |mask| InputFrame {
        buttons_down: mask,
        buttons_pressed: mask,
        ..Default::default()
    };
    runtime.tick(16, press(buttons::ENTER))?;
    let first = first_pcm_block(&mut runtime, 1)?;
    ensure!(first.len() == 768);
    for mask in [buttons::LEFT, 0, buttons::LEFT, 0, 0] {
        runtime.tick(16, press(mask))?;
        let mixed = runtime.host.take_pcm_output();
        ensure!(
            mixed.len() == 768 && mixed.iter().all(|&s| s == [0.0; 2]),
            "paused source must be silent"
        );
    }
    runtime.tick(16, press(buttons::RIGHT))?;
    let resume = runtime.host.take_pcm_output();
    let after_resume = runtime.host.log_snapshot(ClientId(1))?;
    let resume_marks = after_resume
        .records
        .iter()
        .flat_map(|r| r.message.lines())
        .filter_map(|line| line.strip_prefix("CRYS-PCM:"))
        .collect::<Vec<_>>();
    ensure!(
        resume_marks.ends_with(&["pause@768", "pause.repeat@768", "resume@768"]),
        "managed pause/cursor sequence before PCM validation: {resume_marks:#?}",
    );
    ensure!(
        resume.len() == 768,
        "resume did not produce the same mixer quantum"
    );
    for (i, frame) in resume.iter().enumerate() {
        let amp = if i + 768 < 960 { 0.125 } else { 0.0625 };
        let expected = if i % 4 < 2 { amp } else { -amp };
        ensure!(
            *frame == [expected; 2],
            "resume sample {i}: {frame:?}, wanted {expected}"
        );
    }
    runtime.tick(16, press(buttons::ESCAPE))?;
    assert_silent(&mut runtime, 1)?;
    let logs = runtime.host.log_snapshot(ClientId(1))?;
    let marks = logs
        .records
        .iter()
        .flat_map(|r| r.message.lines())
        .filter_map(|line| line.strip_prefix("CRYS-PCM:"))
        .collect::<Vec<_>>();
    ensure!(
        marks
            == [
                "init.before",
                "awake",
                "enable",
                "init.after",
                "start",
                "play",
                "pause@768",
                "pause.repeat@768",
                "resume@768",
                "stop"
            ],
        "{marks:#?}"
    );
    println!(
        "mono-pause: 768 initial samples, five silent mix blocks, exact sample 768 resume through amplitude edge, stop; {}",
        marks.join(" → ")
    );
    Ok(())
}

#[test]
#[ignore = "requires authored Mono pitch fixture and exact original support assemblies"]
fn recent_mono_audio_source_pitch_advances_actual_mixer_transport() -> Result<()> {
    let fixture =
        PathBuf::from(std::env::var_os("UNITY_PITCH_FIXTURE").context("UNITY_PITCH_FIXTURE")?);
    let state = PathBuf::from(std::env::var_os("UNITY_PITCH_STATE").context("UNITY_PITCH_STATE")?);
    std::fs::create_dir(&state).context("fresh pitch fixture state required")?;
    let project = serde_json::from_value(serde_json::json!({
        "schema":2, "name":"unity-mono-pitch", "content_revision":"1", "assets":"game",
        "canvas":[1280,720],
        "clients":[{"name":"game","adapter":"unity","game":"pitch-fixture",
                    "config":{"data_dir":"Smoke_Data","backend":"mono","canvas":[1280,720]}}]
    }))?;
    let mut registry = crysirror_runtime::AdapterRegistry::default();
    register(&mut registry)?;
    let mut runtime =
        crysirror_runtime::runtime::Runtime::with_asset_root(project, &fixture, &state, registry)?;
    let until = Instant::now() + Duration::from_secs(15);
    while runtime.poll_vm_preparations()? {
        ensure!(
            Instant::now() < until,
            "pitch fixture preparation timed out"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    runtime.tick(16, InputFrame::default())?;
    runtime.host.take_pcm_output();
    let press = |mask| InputFrame {
        buttons_down: mask,
        buttons_pressed: mask,
        ..Default::default()
    };
    runtime.tick(16, press(buttons::ENTER))?;
    let mut block = runtime.host.take_pcm_output();
    let until = Instant::now() + Duration::from_secs(3);
    while block.iter().all(|&sample| sample == [0.0; 2]) {
        ensure!(
            Instant::now() < until,
            "pitched source never reached the mixer"
        );
        std::thread::sleep(Duration::from_millis(2));
        runtime.tick(16, InputFrame::default())?;
        block = runtime.host.take_pcm_output();
    }
    let first = runtime
        .host
        .channel_audio
        .playback_info(1, 1)?
        .context("no live pitched channel")?;
    ensure!(
        block.len() == 768 && first.position_frames == 384 && first.source_rate == 48000,
        "{first:?}"
    );
    runtime.tick(16, press(buttons::RIGHT))?;
    let block = runtime.host.take_pcm_output();
    let next = runtime
        .host
        .channel_audio
        .playback_info(1, 1)?
        .context("pitch change lost the channel")?;
    let trace = runtime.host.log_snapshot(ClientId(1))?;
    let marks = trace
        .records
        .iter()
        .flat_map(|r| r.message.lines())
        .filter_map(|line| line.strip_prefix("CRYS-PCM:"))
        .collect::<Vec<_>>();
    ensure!(marks.last() == Some(&"pitch.restore"), "{marks:#?}");
    ensure!(
        block.len() == 768 && block.iter().any(|&s| s != [0.0; 2]) && next.position_frames == 1152,
        "{next:?}"
    );
    runtime.tick(16, press(buttons::ESCAPE))?;
    assert_silent(&mut runtime, 1)?;
    println!(
        "mono-pitch: true 48kHz transport advances 384 source frames at 0.5 pitch and another 768 at 1.0, same channel, stop silence"
    );
    Ok(())
}
