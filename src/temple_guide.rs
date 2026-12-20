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
        title: "Prohibido salas iguales pegadas",
        detail: "Nunca puedes pegar 2 iguales (Guardhouse-Guardhouse, Commander-Commander, etc.). Úsalo rodeando al socio.",
    },
    TempleGuideEntry {
        tag: "REGLA",
        title: "Reglas T-R-T (máx. 1 por sala)",
        detail: "En 1 Guardhouse: NO Spymaster+Commander, NO Armoury+Synthflesh, máx. 1 Spymaster/Armoury/Synthflesh.",
    },
    TempleGuideEntry {
        tag: "TIP",
        title: "Selección verde del juego",
        detail: "Si seleccionas una carta antes de pulsar F7, RunePOE2 lee los bordes verdes de PoE 2 (brillante = sinergia/mejora).",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Guardhouse (Garrison)",
        detail: "Conecta a: Path, Commander, Armoury, Synthflesh, Spymaster. T3 con Commander+Armoury.",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Commander's Chamber",
        detail: "Conecta a: Path, Guardhouse. T2 = 2 Guardhouse, T3 = 3 Guardhouse (NO con Spymaster en esa Guardhouse).",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Armoury",
        detail: "Conecta a: Path, Bronzeworks, Alchemy, Guardhouse. T3 con Bronzeworks+Alchemy. Máx. 1 Alchemy por Armoury.",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Bronzeworks (Smithy)",
        detail: "Conecta a: Path, Golem Works, Armoury. T2 = Golem Works o Generator (3-5 casillas), T3 = ambos.",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Generator (Dynamo)",
        detail: "Conecta a: Path, Sacrificial. Energiza en radio 3/4/5 a Smithy, Synthflesh, Golem Works y Transcendent.",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Prosthetic Research (Synthflesh)",
        detail: "Conecta a: Path, Flesh Surgeon, Guardhouse (-> Transcendent Barracks). T3 = Surgeon + energía Generator.",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Flesh Surgeon",
        detail: "SOLO conecta a: Path o Synthflesh Lab. Sube Tier junto a Synthflesh (T2/T3).",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Spymaster's Study",
        detail: "Conecta a: Path, Guardhouse (-> Legion Barracks). Meta-buff a Guardhouse/Commander/Armoury/Smithy/Legion.",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Golem Works (Workshop)",
        detail: "Conecta a: Path, Bronzeworks. T2=1 Generator, T3=2. Meta-buff a Dynamo/Synthflesh/Surgeon/Transc/Alchemy.",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Alchemy / Thaumaturge / Corruption",
        detail: "Alchemy: Path/Thaum/Armoury. Thaum: Path/Sacrif/Alchemy/Corruption (máx. 1 por Corruption). Corruption T3 = doble corrupt.",
    },
    TempleGuideEntry {
        tag: "SALA",
        title: "Sacrificial Chamber / Sealed Vault",
        detail: "Sacrificial: ÚNICA (máx. 1/templo), Path/Dynamo/Corrup/Thaum. Sealed Vault: SOLO Path (+25% Rarity).",
    },
];
