//! Message-window E-mote service (29, group 10). Its two expression banks
//! are separate from the standing planes owned by group 40.
use super::super::story::{Scene, StandingModels};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(crate) struct MessageFace {
    pub(crate) generation: u64,
    pub(crate) models: StandingModels,
    pub(crate) scene: Scene,
    pub(crate) visible: bool,
    // The native expression call changes the selected player only. Each bank
    // keeps its own face and blush until the script selects it again.
    #[serde(default)]
    last_expression: [Option<(usize, usize)>; 2],
}

impl super::Room {
    /// Both script and voice events bind this same pair of players.
    pub(super) fn bind_message_face(&mut self, banks: [String; 2]) -> Result<bool> {
        if self.message_face.as_ref().is_some_and(|face| face.models.uses(&banks)) {
            return Ok(false);
        }
        let generation = self.face_generation.checked_add(1)
            .ok_or_else(|| anyhow::anyhow!("message model generation overflow"))?;
        self.outgoing_face = self.message_face.take().filter(|face| face.visible);
        self.message_face = Some(MessageFace::new(banks, generation));
        self.face_generation = generation;
        Ok(true)
    }
}

impl MessageFace {
    pub(crate) fn new(banks: [String; 2], generation: u64) -> Self {
        let models = StandingModels::new(banks);
        let mut scene = Scene {
            scale: 35,
            ..Scene::default()
        };
        models.publish(&mut scene);
        let mut face = Self {
            generation,
            models,
            scene,
            visible: false,
            last_expression: [None; 2],
        };
        face.publish_expression();
        face
    }

    pub(crate) fn expression(&mut self, face: i32, blush: i32) -> Result<()> {
        self.models.expression(face, blush)?;
        self.publish_expression();
        Ok(())
    }

    pub(crate) fn publish_expression(&mut self) {
        self.models.publish(&mut self.scene);
        self.last_expression[self.models.active_bank()] =
            self.scene.face.zip(self.scene.overlays[1]);
    }

    pub(crate) fn bank_scene(&self, bank: usize) -> Scene {
        let mut scene = self.scene.clone();
        scene.portrait = Some(self.models.banks()[bank].clone());
        if bank != self.models.active_bank() {
            let expression = self.last_expression[bank];
            scene.face = expression.map(|(face, _)| face);
            scene.overlays = [
                self.models.arm_overlay(bank),
                expression.map(|(_, blush)| blush),
            ];
        }
        scene
    }

    pub(crate) fn arm(&mut self, arm: i32) -> Result<()> {
        self.models.arm(arm)?;
        self.models.publish(&mut self.scene);
        Ok(())
    }

    pub(crate) fn validate(&self) -> Result<()> {
        self.models.validate()?;
        for (bank, expr) in self.last_expression.iter().enumerate() {
            ensure!(
                expr.is_none_or(|(face, blush)| if bank == 0 {
                    face < 8 && (8..=9).contains(&blush)
                } else {
                    (1..=6).contains(&face) && (7..=8).contains(&blush)
                }),
                "invalid saved message expression bank"
            );
        }
        let mut derived = Scene {
            scale: 35,
            ..Scene::default()
        };
        self.models.publish(&mut derived);
        derived.pose = self.scene.pose;
        derived.pose_pc = self.scene.pose_pc;
        derived.idle = self.scene.idle;
        derived.idle_pc = self.scene.idle_pc;
        ensure!(
            derived == self.scene,
            "inconsistent message portrait checkpoint"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bank_switch_keeps_the_commanded_pose_and_arm() -> Result<()> {
        let names = ["silky/data/A.PSB".to_owned(), "silky/data/B.PSB".to_owned()];
        let mut face = MessageFace::new(names.clone(), 1);
        face.scene.pose = Some(3);
        face.arm(1)?;
        face.expression(7, 0)?;
        assert_eq!(face.scene.portrait, Some(names[0].clone()));
        assert_eq!(face.scene.face, Some(7));
        assert_eq!(face.scene.overlays, [Some(11), Some(8)]);
        face.expression(8, 1)?;
        assert_eq!(face.scene.portrait, Some(names[1].clone()));
        assert_eq!(face.scene.face, Some(1));
        assert_eq!(face.scene.overlays, [Some(10), Some(8)]);
        assert_eq!(face.scene.pose, Some(3));
        let retained = face.bank_scene(0);
        assert_eq!(retained.portrait.as_ref(), Some(&names[0]));
        assert_eq!(
            (retained.face, retained.overlays),
            (Some(7), [Some(11), Some(8)])
        );
        assert_eq!(retained.pose, face.bank_scene(1).pose);
        assert!(face.validate().is_ok());
        let mut restored: MessageFace = serde_json::from_slice(&serde_json::to_vec(&face)?)?;
        assert_eq!(face.scene, restored.scene);
        restored.scene.scale = 100;
        assert!(restored.validate().is_err());
        Ok(())
    }
}
