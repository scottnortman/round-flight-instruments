//! One exact matching rule for provider bindings and board display selection.
use crate::{Profile, Simulator};
use std::{collections::BTreeMap, io};
#[derive(Clone, Debug)]
pub struct Catalog {
    pub profiles: Vec<Profile>,
    pub manual: bool,
    stock: Vec<Profile>,
    default_dcs: Option<Profile>,
}
impl Catalog {
    pub fn new(profiles: Vec<Profile>, manual: bool) -> io::Result<Self> {
        if profiles.len() > crate::MAX_PROFILES || (manual && profiles.len() > 1) {
            return Err(io::Error::other("Invalid aircraft profile catalog size."));
        }
        for p in &profiles {
            p.live()?;
        }
        // Reject ambiguity before opening simulator/device, not after a flight starts.
        if !manual {
            for (i, p) in profiles.iter().enumerate() {
                if let Some(b) = &p.bindings {
                    for id in &b.identifiers {
                        if profiles[..i].iter().any(|q| {
                            q.aircraft.simulator == p.aircraft.simulator
                                && q.bindings.as_ref().is_some_and(|b| b.matches(id))
                        }) {
                            return Err(io::Error::other(format!("More than one aircraft profile matches {id}. Remove the duplicate identifier or select a profile manually.")));
                        }
                    }
                }
            }
        }
        Ok(Self { profiles, manual, stock: Vec::new(), default_dcs: None })
    }
    pub fn automatic(
        mut profiles: Vec<Profile>,
        simulator: Simulator,
        preferred: Option<Profile>,
    ) -> io::Result<Self> {
        profiles.retain(|p| p.aircraft.simulator == simulator);
        if let Some(preferred) = &preferred {
            if preferred.aircraft.simulator != simulator
                || preferred.bindings.as_ref().is_none_or(|b| b.identifiers.is_empty())
            {
                return Err(io::Error::other("An automatic override needs exact identifiers for the current simulator."));
            }
            profiles.retain(|p| p.profile_uuid != preferred.profile_uuid);
        }
        let mut counts = BTreeMap::new();
        for id in profiles.iter().filter_map(|p| p.bindings.as_ref()).flat_map(|b| &b.identifiers) {
            *counts.entry(id.clone()).or_insert(0) += 1;
        }
        let preferred_bindings = preferred.as_ref().and_then(|p| p.bindings.as_ref());
        for binding in profiles.iter_mut().filter_map(|p| p.bindings.as_mut()) {
            binding.identifiers.retain(|id| {
                counts[id] == 1 && !preferred_bindings.is_some_and(|b| b.matches(id))
            });
        }
        for (id, count) in counts {
            if count > 1 && !preferred_bindings.is_some_and(|b| b.matches(&id)) {
                eprintln!("Aircraft '{id}' has multiple saved profiles. Using standard gauges until a preferred profile is selected.");
            }
        }
        profiles.retain(|p| p.bindings.as_ref().is_some_and(|b| !b.identifiers.is_empty()));
        profiles.extend(preferred);
        let mut catalog = Self::new(profiles, false)?;
        if simulator == Simulator::Dcs {
            use aircraft_bindings::{DCS_DEFAULT_ID, F5_FC, F5_FULL};
            use instrument_core::device::Uuid;
            let preset = |identity, id| {
                let mut profile = Profile::dcs_aircraft(Uuid::v4([id; 16]), identity, "DCS World");
                profile.revision = 1;
                profile
            };
            catalog.stock = ["F-15C", "FA-18C_hornet", F5_FULL, F5_FC]
                .into_iter().enumerate().map(|(i, id)| preset(id, 0xe0 + i as u8)).collect();
            catalog.default_dcs = Some(preset(DCS_DEFAULT_ID, 0xe4));
        }
        Ok(catalog)
    }
    pub fn selected(&self, identity: &str) -> Option<&Profile> {
        if self.manual {
            self.profiles.first().filter(|p| {
                p.bindings
                    .as_ref()
                    .is_none_or(|b| b.identifiers.is_empty() || b.matches(identity))
            })
        } else {
            self.profiles
                .iter()
                .chain(&self.stock)
                .find(|p| p.bindings.as_ref().is_some_and(|b| b.matches(identity)))
                .or(self.default_dcs.as_ref())
        }
    }
    pub fn bindings(&self, simulator: Simulator) -> Vec<aircraft_bindings::Bindings> {
        let mut bindings = self
            .profiles
            .iter()
            .filter(|p| p.aircraft.simulator == simulator)
            .filter_map(|p| p.bindings.clone())
            .filter(|b| self.manual || !b.identifiers.is_empty())
            .collect::<Vec<_>>();
        if simulator == Simulator::Dcs {
            for mut fallback in aircraft_bindings::dcs_stock() {
                fallback
                    .identifiers
                    .retain(|id| !bindings.iter().any(|b| b.matches(id)));
                if !fallback.identifiers.is_empty() {
                    bindings.push(fallback);
                }
            }
        }
        bindings
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use instrument_core::device::Uuid;
    #[test]
    fn automatic_matching_is_exact_ambiguous_matches_fail_and_manual_override_is_scoped() {
        let p = Profile::f15c(Uuid::v4([1; 16]));
        let mut p = Profile { revision: 1, ..p };
        let catalog = Catalog::new(vec![p.clone()], false).unwrap();
        assert!(catalog.selected("F-15C").is_some());
        assert!(catalog.selected("F-15E").is_none());
        assert!(Catalog::new(vec![p.clone(), p.clone()], false).is_err());
        assert!(Catalog::new(vec![p.clone()], true)
            .unwrap()
            .selected("F-15E")
            .is_none());
        p.bindings = None;
        assert!(Catalog::new(vec![p], true)
            .unwrap()
            .selected("Legacy manual identity")
            .is_some());
    }

    #[test]
    fn live_defaults_and_preference_are_independent_of_scanning() {
        use aircraft_bindings::{F5_FC, F5_FULL};
        let stock = Catalog::automatic(Vec::new(), Simulator::Dcs, None).unwrap();
        for identity in [F5_FULL, F5_FC] {
            assert_eq!(stock.selected(identity).unwrap().live().unwrap().airspeed_max, 850);
        }
        assert_eq!(stock.selected("Unlisted aircraft").unwrap().name, "Standard DCS gauges");
        let mut preferred = Profile::dcs_aircraft(Uuid::v4([7; 16]), F5_FULL, "F-5E");
        preferred.revision = 3;
        preferred.gauges.airspeed.full_scale_kias = 720;
        let mut duplicate = preferred.clone();
        duplicate.profile_uuid = Uuid::v4([8; 16]).to_string();
        let automatic = Catalog::automatic(
            vec![duplicate.clone(), preferred.clone()], Simulator::Dcs, None
        ).unwrap();
        assert_eq!(automatic.selected(F5_FULL).unwrap().gauges.airspeed.full_scale_kias, 850);
        let automatic = Catalog::automatic(vec![duplicate], Simulator::Dcs, Some(preferred.clone())).unwrap();
        assert_eq!(automatic.selected(F5_FULL), Some(&preferred));
        assert_eq!(automatic.selected(F5_FC).unwrap().gauges.airspeed.full_scale_kias, 850);
        assert_eq!(automatic.selected("F-15C").unwrap().gauges.airspeed.full_scale_kias, 1000);
    }
}
