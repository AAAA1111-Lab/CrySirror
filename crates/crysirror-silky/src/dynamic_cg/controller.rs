//! Native group 48 has a prepared player and a presented player. The script can
//! change the prepared tracks without disturbing the outgoing composition.
use super::{CgCommand, OpacityRamp, model_path};
use crate::mes::machine::Value;
use crate::story::Scene;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

impl CgCommand {
    pub(crate) fn from_arguments(args: &[Value]) -> Result<Self> {
        use Value::{Bytes, Int};
        Ok(match args {
            [Bytes(raw), Int(0), Int(48)] => {
                let stem = std::str::from_utf8(raw)?;
                model_path(stem, false)?;
                Self::Load(stem.to_ascii_uppercase())
            }
            [Int(n), Int(1), Int(48)] => Self::Difference(usize::try_from(*n)?),
            [Int(2), Int(48)] => Self::Present,
            [Int(n), Int(3), Int(48)] if *n >= 0 => Self::Transition(*n),
            [Int(n), Int(15), Int(48)] => Self::Main(usize::try_from(*n)?),
            _ => bail!("unsupported dynamic CG operands {args:?}"),
        })
    }

    pub(super) fn configure(&self, scene: &mut Scene, pc: usize, alternate: bool) -> Result<()> {
        match self {
            Self::Load(stem) => {
                *scene = Scene {
                    background: std::mem::take(&mut scene.background),
                    music: scene.music,
                    portrait: Some(model_path(stem, alternate)?),
                    cg_load_pc: Some(pc),
                    scale: 100,
                    ..Scene::default()
                };
            }
            Self::Main(index) => {
                scene.pose = Some(*index);
                scene.pose_pc = Some(pc);
            }
            Self::Difference(index) => {
                scene.face = Some(*index);
                scene.cg_face_pc = Some(pc);
            }
            Self::Present => scene.cg_present_pc = Some(pc),
            Self::Transition(_) => bail!("fade requires a presented player"),
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CgPhase {
    Ready,
    Prepare,
    Transition,
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct CgController {
    pub(crate) planes: [Option<Scene>; 2],
    pub(crate) front: usize,
    pub(crate) generations: [u64; 2],
    pub(crate) pending: bool,
    pub(crate) ramp: Option<OpacityRamp>,
}

impl CgController {
    pub(crate) fn apply(
        &mut self,
        command: &CgCommand,
        pc: usize,
        alternate: bool,
    ) -> Result<CgPhase> {
        ensure!(self.ramp.is_none(), "CG transition is still pending");
        let back = 1 - self.front;
        match command {
            CgCommand::Load(_) => {
                let mut plane = Scene::default();
                command.configure(&mut plane, pc, alternate)?;
                self.generations[back] = self.generations[0]
                    .max(self.generations[1])
                    .checked_add(1)
                    .context("CG generation overflow")?;
                self.planes[back] = Some(plane);
                self.pending = true;
                Ok(CgPhase::Prepare)
            }
            CgCommand::Main(_) | CgCommand::Difference(_) => {
                let target = if self.pending { back } else { self.front };
                command.configure(
                    self.planes[target]
                        .as_mut()
                        .context("CG track without a player")?,
                    pc,
                    alternate,
                )?;
                Ok(CgPhase::Ready)
            }
            CgCommand::Present => {
                if self.pending {
                    self.front = back;
                    self.pending = false;
                }
                command.configure(
                    self.planes[self.front]
                        .as_mut()
                        .context("CG present without a player")?,
                    pc,
                    alternate,
                )?;
                self.ramp = Some(OpacityRamp::present(pc));
                Ok(CgPhase::Transition)
            }
            CgCommand::Transition(steps) => {
                self.pending = false;
                self.planes[back] = None;
                if self.planes[self.front].is_none() || *steps == 0 {
                    self.planes[self.front] = None;
                    return Ok(CgPhase::Ready);
                }
                self.ramp = Some(OpacityRamp::new(pc, 255, 0, u32::try_from(*steps)?));
                Ok(CgPhase::Transition)
            }
        }
    }

    pub(crate) fn finish_transition(&mut self) -> Result<usize> {
        let ramp = self.ramp.context("missing dynamic CG transition")?;
        ensure!(ramp.step == ramp.steps, "unfinished CG transition");
        self.ramp = None;
        self.planes[1 - self.front] = None;
        if ramp.to == 0 {
            self.planes[self.front] = None;
            Ok(3)
        } else {
            Ok(2)
        }
    }

    pub(crate) fn validate_stable(&self) -> Result<()> {
        ensure!(
            self.front < 2 && self.ramp.is_none(),
            "invalid saved CG transition"
        );
        ensure!(
            self.planes[1 - self.front].is_some() == self.pending,
            "invalid saved CG owner"
        );
        for (i, plane) in self
            .planes
            .iter()
            .enumerate()
            .filter_map(|(i, p)| Some((i, p.as_ref()?)))
        {
            let member = plane.portrait.as_deref().context("missing CG member")?;
            crate::profile::check_asset(member, "data", ".PSB")?;
            ensure!(
                self.generations[i] != 0
                    && plane.cg_load_pc.is_some()
                    && (i != self.front || plane.cg_present_pc.is_some())
                    && plane.scale == 100
                    && plane.background.is_empty()
                    && plane.music.is_none()
                    && plane.idle.is_none()
                    && plane.idle_pc.is_none()
                    && plane.overlays == [None; 2]
                    && plane.standing_plane == 0
                    && plane.standing_offset == [0; 2]
                    && plane.face.is_some() == plane.cg_face_pc.is_some()
                    && plane.pose.is_some() == plane.pose_pc.is_some(),
                "invalid saved CG player"
            );
        }
        Ok(())
    }
}
