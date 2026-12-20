#[derive(Debug, Clone, Copy)]
pub struct TempleGuideEntry {
    pub tag: &'static str,
    pub title: &'static str,
    pub detail: &'static str,
}

pub const TEMPLE_GUIDE: &[TempleGuideEntry] = &[
    TempleGuideEntry {
        tag: "ATZIRI",
        title: "Cómo abrir a Atziri",
        detail: "1) Mata a Xipocado (Architect) en Nv 75+ para desbloquear Royal Access.",
    },
    TempleGuideEntry {
        tag: "ATZIRI",
        title: "Regla doble de conexión",
        detail: "Conecta Royal Access Chamber Y Atziri's Chamber en el mismo run; visita Royal Access antes.",
    },
    TempleGuideEntry {
        tag: "REGLA",
        title: "Cartas Path fijas (no rotan)",
        detail: "Las Path no se pueden girar. Usa rectas NE+SO; las curvas no abren puertas interiores.",
    },
    TempleGuideEntry {
        tag: "REGLA",
        title: "Ramas laterales (1 casilla)",
        detail: "Pon salas de contenido a máximo 1 casilla de tu autopista principal para evitar que se destruyan.",
    },
    TempleGuideEntry {
        tag: "REGLA",
        title: "No pongas 2 Guardhouse pegadas",
        detail: "PoE 2 bloquea poner 2 salas iguales juntas (ej. Guardhouse al lado de Guardhouse). Rodéala a Commander (T3).",
    },
    TempleGuideEntry {
        tag: "TIP",
        title: "Selección verde del juego",
        detail: "Si seleccionas una carta antes de pulsar F7, RunePOE2 lee los bordes verdes de PoE 2 (brillante = sinergia/mejora).",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Guardhouse (Garrison)",
        detail: "+Packs mágicos (+10/15/20%). Sube con Commander/Armoury. +Prosthetic=Transcendent, +Spymaster=Legion.",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Commander's Chamber",
        detail: "Mejora monstruos Raros (15/30/60%) y da Medallions. Sube Tier junto a Guardhouse.",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Bronzeworks (Smithy)",
        detail: "Cofres con Rareza + Forging Workbench. Requiere Generator; sube Tier con Golem Works.",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Generator (Dynamo)",
        detail: "Energiza en radio de 3 a 5 casillas (Bronzeworks/Prosthetic). Sube junto a Bronzeworks.",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Prosthetic Research (Synthflesh)",
        detail: "Aumenta XP ganada. Requiere Generator; combina con Guardhouse -> Transcendent Barracks.",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Spymaster's Study",
        detail: "Multiplica efecto de Guardhouse, Commander, Armoury, Bronzeworks y Legion Barracks.",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Thaumaturge / Golem Works",
        detail: "Thaumaturge potencia Corruption/Sacrificial/Vault; Golem Works potencia Generator/Smithy/Synthflesh.",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Armoury / Alchemy / Corruption",
        detail: "Armoury escala Humanoides (sube con Smithy/Alchemy). Corruption/Sacrificial: crafteo y doble corrupt.",
    },
];
