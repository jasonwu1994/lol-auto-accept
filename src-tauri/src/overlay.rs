//! The floating in-game window: which panels the user shows in it, in which order, and
//! whether a panel has anything to show right now. The window itself is created and placed
//! by the augment monitor, which already tracks the game window and the foreground.

use serde::{Deserialize, Serialize};

pub const PANEL_AUGMENT: &str = "augment";
pub const PANEL_DUO: &str = "duo";
pub const PANEL_ARAM: &str = "aram";
pub const PANEL_RECENT: &str = "recent";
/// Every panel the window knows, in the default order.
pub const PANEL_IDS: [&str; 4] = [PANEL_AUGMENT, PANEL_DUO, PANEL_ARAM, PANEL_RECENT];
/// Howling Abyss: ARAM and its variants.
const ARAM_MAP_ID: u64 = 12;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OverlayPanelSetting {
    pub id: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct OverlayConfig {
    pub enabled: bool,
    /// Every known panel exactly once; the order is the tab order in the window.
    pub panels: Vec<OverlayPanelSetting>,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            panels: PANEL_IDS
                .iter()
                .map(|id| OverlayPanelSetting {
                    id: (*id).into(),
                    enabled: true,
                })
                .collect(),
        }
    }
}

impl OverlayConfig {
    /// Keeps the saved order and choice of known panels, drops unknown or repeated ones,
    /// and appends panels added by newer versions (shown by default).
    pub fn migrate(&mut self) {
        let mut panels: Vec<OverlayPanelSetting> = Vec::new();
        for panel in &self.panels {
            if PANEL_IDS.contains(&panel.id.as_str()) && !panels.iter().any(|p| p.id == panel.id) {
                panels.push(panel.clone());
            }
        }
        for id in PANEL_IDS {
            if !panels.iter().any(|p| p.id == id) {
                panels.push(OverlayPanelSetting {
                    id: id.into(),
                    enabled: true,
                });
            }
        }
        self.panels = panels;
    }

    pub fn is_valid(&self) -> bool {
        self.panels.len() == PANEL_IDS.len()
            && PANEL_IDS
                .iter()
                .all(|id| self.panels.iter().filter(|p| p.id == *id).count() == 1)
    }

    /// Whether the window should be shown automatically: it is switched on and at least one
    /// panel the user shows has content.
    pub fn has_content(&self, context: &OverlayContext) -> bool {
        self.enabled
            && self
                .panels
                .iter()
                .any(|p| p.enabled && panel_available(&p.id, context))
    }
}

/// What the app knows about the current game, as far as the panels care.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OverlayContext {
    /// Augment recognition (and with it the hero guide) is switched on.
    pub augment_enabled: bool,
    pub in_champ_select: bool,
    pub in_game: bool,
    pub map_id: Option<u64>,
}

/// Whether a panel has content in this context, whether or not the user shows it.
pub fn panel_available(id: &str, context: &OverlayContext) -> bool {
    let in_match = context.in_champ_select || context.in_game;
    match id {
        PANEL_AUGMENT => context.augment_enabled,
        PANEL_DUO | PANEL_RECENT => in_match,
        PANEL_ARAM => in_match && context.map_id == Some(ARAM_MAP_ID),
        _ => false,
    }
}

/// The panels with content right now, in the default order.
pub fn available_panels(context: &OverlayContext) -> Vec<String> {
    PANEL_IDS
        .iter()
        .filter(|id| panel_available(id, context))
        .map(|id| (*id).into())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(id: &str, enabled: bool) -> OverlayPanelSetting {
        OverlayPanelSetting {
            id: id.into(),
            enabled,
        }
    }

    #[test]
    fn migrate_keeps_saved_order_and_appends_new_panels() {
        let mut config = OverlayConfig {
            enabled: false,
            panels: vec![
                panel("aram", false),
                panel("gone", true),
                panel("aram", true),
                panel("augment", true),
            ],
        };
        config.migrate();
        assert!(config.is_valid());
        assert_eq!(
            config.panels,
            vec![
                panel("aram", false),
                panel("augment", true),
                panel("duo", true),
                panel("recent", true)
            ]
        );
        assert!(!config.enabled);
    }

    #[test]
    fn rejects_missing_or_repeated_panels() {
        let mut config = OverlayConfig::default();
        assert!(config.is_valid());
        config.panels.pop();
        assert!(!config.is_valid());
        config.panels.push(panel("duo", true));
        assert!(!config.is_valid());
    }

    #[test]
    fn panels_have_content_only_in_their_context() {
        let idle = OverlayContext::default();
        assert!(available_panels(&idle).is_empty());

        let summoners_rift = OverlayContext {
            in_champ_select: true,
            map_id: Some(11),
            ..idle
        };
        assert_eq!(available_panels(&summoners_rift), vec!["duo", "recent"]);

        let aram_game = OverlayContext {
            in_game: true,
            map_id: Some(12),
            augment_enabled: true,
            ..idle
        };
        assert_eq!(
            available_panels(&aram_game),
            vec!["augment", "duo", "aram", "recent"]
        );
    }

    #[test]
    fn shows_automatically_only_for_an_enabled_panel_with_content() {
        let context = OverlayContext {
            in_game: true,
            map_id: Some(11),
            ..OverlayContext::default()
        };
        let mut config = OverlayConfig::default();
        assert!(config.has_content(&context));

        // Only the ARAM panel is shown, and this is not an ARAM game.
        for p in &mut config.panels {
            p.enabled = p.id == "aram";
        }
        assert!(!config.has_content(&context));

        config = OverlayConfig {
            enabled: false,
            ..OverlayConfig::default()
        };
        assert!(!config.has_content(&context));
    }
}
