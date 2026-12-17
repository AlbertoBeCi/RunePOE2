#[derive(Debug, Clone, Copy)]
pub struct RumourEntry {
    pub tier: &'static str,
    pub rumour: &'static str,
    pub zone: &'static str,
    pub summary: &'static str,
}

/// All 20 PoE 2 (1.0) Uncharted Waters Expedition Rumours ordered from best (S+) to worst (C).
pub const EXPEDITION_RUMOURS: &[RumourEntry] = &[
    RumourEntry {
        tier: "S+",
        rumour: "Fallen stars...",
        zone: "Moor of Fallen Skies",
        summary: "Gran Expedición con pilar gigante de 8-10 runas (top farm).",
    },
    RumourEntry {
        tier: "S",
        rumour: "Unknown ruins...",
        zone: "Exhumed Ruins",
        summary: "3 Leylines activan Torre Precursor y revelan otra región gratis.",
    },
    RumourEntry {
        tier: "S",
        rumour: "Origin of the fall...",
        zone: "Obscure Island",
        summary: "Jefe Olroth, Origin of the Fall (Shattered Triskelion y loot top).",
    },
    RumourEntry {
        tier: "S",
        rumour: "Reflective waters...",
        zone: "The Fractured Lake",
        summary: "Mapa único con espejo fragmentado y monstruos raros reflejados.",
    },
    RumourEntry {
        tier: "A",
        rumour: "Stardrinker...",
        zone: "Secluded Temple",
        summary: "Jefe Uhtred, the Stardrinker.",
    },
    RumourEntry {
        tier: "A",
        rumour: "The last to fall...",
        zone: "Mournful Cliffside",
        summary: "Jefe Vorana, Last to Fall.",
    },
    RumourEntry {
        tier: "A",
        rumour: "End of the circle...",
        zone: "Sprawling Jungle",
        summary: "Jefe Medved, the Fallen Seer.",
    },
    RumourEntry {
        tier: "A",
        rumour: "Crazed Chieftain...",
        zone: "The Jade Isles",
        summary: "Jefe de anomalía (Manoki) con gemas de soporte raras.",
    },
    RumourEntry {
        tier: "A",
        rumour: "Sulphite!",
        zone: "Scorched Cay",
        summary: "Remnants con alta Rareza de objetos + jefe oculto de sulfito.",
    },
    RumourEntry {
        tier: "A",
        rumour: "A good fellow...",
        zone: "Moment of Zen",
        summary: "Mapa único con Nameless Seer (único gratis a elegir).",
    },
    RumourEntry {
        tier: "A",
        rumour: "Almost paradise",
        zone: "Untainted Paradise",
        summary: "Mapa único con ganancia masiva de experiencia (XP).",
    },
    RumourEntry {
        tier: "B",
        rumour: "Somethin' fishy...",
        zone: "Barren Atoll",
        summary: "Strongboxes y cofres ocultos de contrabandistas.",
    },
    RumourEntry {
        tier: "B",
        rumour: "All that glitters...",
        zone: "Castaway",
        summary: "Mapa único (Torrek) con conversión masiva de oro.",
    },
    RumourEntry {
        tier: "B",
        rumour: "Cold as ice...",
        zone: "Frigid Bluffs",
        summary: "Buenos remnants generales de mejora de monstruos.",
    },
    RumourEntry {
        tier: "B",
        rumour: "Endless cliffs...",
        zone: "Craggy Peninsula",
        summary: "Layout abierto con tótems y Rogue Exiles.",
    },
    RumourEntry {
        tier: "B",
        rumour: "Nothin' to drink...",
        zone: "Stagnant Basin",
        summary: "Layout abierto con explosiones gigantes (oil derricks).",
    },
    RumourEntry {
        tier: "C",
        rumour: "Warm but risky...",
        zone: "Grazed Prairie",
        summary: "Encuentros con espíritus Azmeri.",
    },
    RumourEntry {
        tier: "C",
        rumour: "It's dry at least...",
        zone: "Sloughed Gully",
        summary: "Remnants de efectividad de monstruos.",
    },
    RumourEntry {
        tier: "C",
        rumour: "Wild roaming free...",
        zone: "Lush Isle",
        summary: "Isla estándar de expedición.",
    },
    RumourEntry {
        tier: "C",
        rumour: "Bleak and awful...",
        zone: "Bleached Shoals",
        summary: "Layout incómodo / menor valor general.",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn tier_rank(t: &str) -> u8 {
        match t {
            "S+" => 0,
            "S" => 1,
            "A" => 2,
            "B" => 3,
            "C" => 4,
            _ => 99,
        }
    }

    #[test]
    fn test_rumours_sorted_best_to_worst() {
        assert_eq!(EXPEDITION_RUMOURS.len(), 20);
        for w in EXPEDITION_RUMOURS.windows(2) {
            assert!(tier_rank(w[0].tier) <= tier_rank(w[1].tier));
        }
    }
}
