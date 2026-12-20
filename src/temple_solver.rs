use std::collections::{HashSet, VecDeque};

pub const DIR_NE: u8 = 1; // +u
pub const DIR_SW: u8 = 2; // -u
pub const DIR_NW: u8 = 4; // +v
pub const DIR_SE: u8 = 8; // -v
pub const DIR_ALL: u8 = DIR_NE | DIR_SW | DIR_NW | DIR_SE;

pub fn opp_dir(d: u8) -> u8 {
    match d {
        DIR_NE => DIR_SW,
        DIR_SW => DIR_NE,
        DIR_NW => DIR_SE,
        DIR_SE => DIR_NW,
        _ => 0,
    }
}

pub fn dir_delta(d: u8) -> (i32, i32) {
    match d {
        DIR_NE => (1, 0),
        DIR_SW => (-1, 0),
        DIR_NW => (0, 1),
        DIR_SE => (0, -1),
        _ => (0, 0),
    }
}

pub fn doors_label(doors: u8) -> String {
    let mut parts = Vec::new();
    if (doors & DIR_NE) != 0 {
        parts.push("NE");
    }
    if (doors & DIR_SW) != 0 {
        parts.push("SO");
    }
    if (doors & DIR_NW) != 0 {
        parts.push("NO");
    }
    if (doors & DIR_SE) != 0 {
        parts.push("SE");
    }
    if parts.is_empty() {
        "-".to_string()
    } else {
        parts.join("+")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomKind {
    Path,
    Guardhouse,
    Commander,
    Armoury,
    Bronzeworks,
    Generator,
    Spymaster,
    Synthflesh,
    FleshSurgeon,
    GolemWorks,
    Alchemy,
    Thaumaturge,
    Corruption,
    Sacrificial,
    SealedVault,
    Other,
}

pub fn classify_room_card(name: &str, is_path: bool) -> RoomKind {
    if is_path {
        return RoomKind::Path;
    }
    let l = name.to_lowercase();
    if l.contains("guardhouse") || l.contains("uardhouse") || l.contains("guard") || l.contains("garrison") || l.contains("barracks") || l.contains("hall of war") {
        RoomKind::Guardhouse
    } else if l.contains("commander") || l.contains("ommander") {
        RoomKind::Commander
    } else if l.contains("armoury") || l.contains("armory") || l.contains("foundry") {
        RoomKind::Armoury
    } else if l.contains("bronzeworks") || l.contains("bronzlworks") || l.contains("bronziworks") || l.contains("smithy") || l.contains("forge") {
        RoomKind::Bronzeworks
    } else if l.contains("generator") || l.contains("dynamo") || l.contains("solar nexus") {
        RoomKind::Generator
    } else if l.contains("spymaster") {
        RoomKind::Spymaster
    } else if l.contains("prosthetic") || l.contains("synthflesh") || l.contains("synth lab") {
        RoomKind::Synthflesh
    } else if l.contains("surgeon") {
        RoomKind::FleshSurgeon
    } else if l.contains("golem") || l.contains("workshop") {
        RoomKind::GolemWorks
    } else if l.contains("alchemy") || l.contains("chamber of souls") {
        RoomKind::Alchemy
    } else if l.contains("thaumaturge") {
        RoomKind::Thaumaturge
    } else if l.contains("corruption") || l.contains("crimson hall") {
        RoomKind::Corruption
    } else if l.contains("sacrific") || l.contains("altar") {
        RoomKind::Sacrificial
    } else if l.contains("sealed vault") || l.contains("treasure vault") || l.contains("vault") {
        RoomKind::SealedVault
    } else {
        RoomKind::Other
    }
}

/// Official PoE 2 Vaal Temple direct-neighbor compatibility matrix (derived from game rules + Atziri Temple Editor).
pub fn is_neighbor_allowed(a: RoomKind, b: RoomKind) -> bool {
    use RoomKind::*;
    if a == Path || b == Path {
        return true;
    }
    if a == b {
        return false; // No identical Content Rooms directly adjacent
    }
    let (x, y) = if (a as u8) <= (b as u8) { (a, b) } else { (b, a) };
    matches!(
        (x, y),
        (Guardhouse, Commander)
            | (Guardhouse, Armoury)
            | (Guardhouse, Synthflesh)
            | (Guardhouse, Spymaster)
            | (Armoury, Bronzeworks)
            | (Armoury, Alchemy)
            | (Bronzeworks, GolemWorks)
            | (Synthflesh, FleshSurgeon)
            | (Alchemy, Thaumaturge)
            | (Thaumaturge, Corruption)
            | (Thaumaturge, Sacrificial)
            | (Corruption, Sacrificial)
            | (Generator, Sacrificial)
    )
}

/// Checks PoE 2's hard illegal placement rules (Unique room + T-R-T max-1-neighbor rules).
pub fn violates_trt_or_unique(
    grid: &[[TempleTile; 9]; 9],
    u: usize,
    v: usize,
    cand: RoomKind,
    placed_kinds: &[[Option<RoomKind>; 9]; 9],
) -> bool {
    use RoomKind::*;
    // Sacrificial Chamber is UNIQUE: max 1 per temple
    if cand == Sacrificial {
        for r in 0..9 {
            for c in 0..9 {
                if placed_kinds[r][c] == Some(Sacrificial) {
                    return true;
                }
            }
        }
    }

    let tile_room = |ru: usize, rv: usize| -> Option<RoomKind> {
        placed_kinds[ru][rv].or_else(|| match grid[ru][rv].kind {
            TileKind::Guardhouse => Some(Guardhouse),
            TileKind::Commander => Some(Commander),
            TileKind::Path => Some(Path),
            TileKind::ContentRoom => Some(Other),
            _ => None,
        })
    };

    let mut neighbors = Vec::with_capacity(4);
    for &d in &ALL_DIRS {
        let (du, dv) = dir_delta(d);
        let nu = u as i32 + du;
        let nv = v as i32 + dv;
        if (0..9).contains(&nu) && (0..9).contains(&nv) {
            neighbors.push((nu as usize, nv as usize));
        }
    }

    let count_around = |ru: usize, rv: usize, target: RoomKind| -> usize {
        let mut cnt = 0;
        for &d in &ALL_DIRS {
            let (du, dv) = dir_delta(d);
            let nu = ru as i32 + du;
            let nv = rv as i32 + dv;
            if (0..9).contains(&nu) && (0..9).contains(&nv) {
                if tile_room(nu as usize, nv as usize) == Some(target) {
                    cnt += 1;
                }
            }
        }
        cnt
    };

    for &(nu, nv) in &neighbors {
        let Some(nr) = tile_room(nu, nv) else { continue };
        // Same room directly touching is forbidden
        if nr == cand && cand != Path {
            return true;
        }
        // T-R-T rules verified from PoE 2 & Atziri Temple Editor
        match (cand, nr) {
            (Thaumaturge, Corruption) if count_around(nu, nv, Thaumaturge) >= 1 => return true,
            (Armoury, Guardhouse)
                if count_around(nu, nv, Armoury) >= 1
                    || count_around(nu, nv, Synthflesh) >= 1 =>
            {
                return true
            }
            (Synthflesh, Guardhouse)
                if count_around(nu, nv, Synthflesh) >= 1
                    || count_around(nu, nv, Armoury) >= 1 =>
            {
                return true
            }
            (Spymaster, Guardhouse)
                if count_around(nu, nv, Spymaster) >= 1
                    || count_around(nu, nv, Commander) >= 1 =>
            {
                return true
            }
            (Commander, Guardhouse) if count_around(nu, nv, Spymaster) >= 1 => return true,
            (Alchemy, Armoury) if count_around(nu, nv, Alchemy) >= 1 => return true,
            _ => {}
        }
    }
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileKind {
    Empty,
    Path,
    Guardhouse,
    Commander,
    ContentRoom,
    Architect,
}

#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct TempleTile {
    pub kind: TileKind,
    pub doors: u8,
    /// PoE 2 live placement highlight: 0 = none/blocked, 1 = dim green valid, 2 = bright green synergy
    pub valid_green: u8,
    pub screen_x: i32,
    pub screen_y: i32,
}

impl Default for TempleTile {
    fn default() -> Self {
        Self {
            kind: TileKind::Empty,
            doors: 0,
            valid_green: 0,
            screen_x: 0,
            screen_y: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RoomCard {
    pub slot: usize,
    pub name: String,
    pub is_path: bool,
    pub doors: u8,
    pub screen_x: i32,
    pub screen_y: i32,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct PlacementStep {
    pub step_num: usize,
    pub card_slot: usize,
    pub card_name: String,
    pub card_doors: u8,
    pub is_side_room: bool,
    pub card_x: i32,
    pub card_y: i32,
    pub target_u: usize,
    pub target_v: usize,
    pub target_x: i32,
    pub target_y: i32,
}

#[derive(Debug, Clone)]
pub struct TemplePlan {
    pub steps: Vec<PlacementStep>,
    pub synergy_tips: Vec<String>,
    pub route_points: Vec<(i32, i32)>,
    pub remaining_steps_to_atziri: usize,
    pub atziri_x: i32,
    pub atziri_y: i32,
}

const ALL_DIRS: [u8; 4] = [DIR_NE, DIR_NW, DIR_SE, DIR_SW];

fn compute_connected_and_frontier(
    grid: &[[TempleTile; 9]; 9],
) -> ([[bool; 9]; 9], Vec<(usize, usize, u8)>) {
    let mut connected = [[false; 9]; 9];
    let mut q = VecDeque::new();
    connected[0][4] = true;
    q.push_back((0usize, 4usize));

    while let Some((u, v)) = q.pop_front() {
        let cur = grid[u][v];
        for &d in &ALL_DIRS {
            if (cur.doors & d) == 0 {
                continue;
            }
            let (du, dv) = dir_delta(d);
            let nu = u as i32 + du;
            let nv = v as i32 + dv;
            if (0..9).contains(&nu) && (0..9).contains(&nv) {
                let (nu, nv) = (nu as usize, nv as usize);
                let next = grid[nu][nv];
                if !connected[nu][nv]
                    && next.kind == TileKind::Path
                    && (next.doors & opp_dir(d)) != 0
                {
                    connected[nu][nv] = true;
                    q.push_back((nu, nv));
                }
            }
        }
    }

    // Open frontier: empty cells adjacent to a connected tile with an open door pointing into them
    let mut frontier = Vec::new();
    for u in 0..9 {
        for v in 0..9 {
            if !connected[u][v] {
                continue;
            }
            let cur = grid[u][v];
            for &d in &ALL_DIRS {
                if (cur.doors & d) == 0 {
                    continue;
                }
                let (du, dv) = dir_delta(d);
                let nu = u as i32 + du;
                let nv = v as i32 + dv;
                if (0..9).contains(&nu) && (0..9).contains(&nv) {
                    let (nu, nv) = (nu as usize, nv as usize);
                    if grid[nu][nv].kind == TileKind::Empty {
                        frontier.push((nu, nv, opp_dir(d)));
                    }
                }
            }
        }
    }

    (connected, frontier)
}

fn bfs_to_goal_from_frontier(
    grid: &[[TempleTile; 9]; 9],
    connected: &[[bool; 9]; 9],
    frontier: &[(usize, usize, u8)],
) -> (usize, Vec<(usize, usize)>) {
    let goal = (8usize, 4usize);
    if connected[goal.0][goal.1] && (grid[goal.0][goal.1].doors & DIR_NE) != 0 {
        return (0, vec![goal]);
    }

    let mut dist = [[usize::MAX; 9]; 9];
    let mut parent: [[Option<(usize, usize)>; 9]; 9] = [[None; 9]; 9];
    let mut bq = VecDeque::new();

    for &(fu, fv, _) in frontier {
        if dist[fu][fv] == usize::MAX {
            dist[fu][fv] = 1;
            bq.push_back((fu, fv));
        }
    }

    while let Some((u, v)) = bq.pop_front() {
        if (u, v) == goal {
            break;
        }
        let d = dist[u][v];
        // Order neighbors to prefer NE (+u) and staying near center v=4
        let mut dirs = Vec::with_capacity(4);
        dirs.push(DIR_NE);
        if v < 4 {
            dirs.push(DIR_NW);
            dirs.push(DIR_SE);
        } else {
            dirs.push(DIR_SE);
            dirs.push(DIR_NW);
        }
        dirs.push(DIR_SW);

        for dir in dirs {
            let (du, dv) = dir_delta(dir);
            let nu = u as i32 + du;
            let nv = v as i32 + dv;
            if (0..9).contains(&nu) && (0..9).contains(&nv) {
                let (nu, nv) = (nu as usize, nv as usize);
                let passable = grid[nu][nv].kind == TileKind::Empty || (nu, nv) == goal;
                if passable && dist[nu][nv] == usize::MAX {
                    dist[nu][nv] = d + 1;
                    parent[nu][nv] = Some((u, v));
                    bq.push_back((nu, nv));
                }
            }
        }
    }

    if dist[goal.0][goal.1] == usize::MAX {
        return (usize::MAX, Vec::new());
    }

    let mut path = Vec::new();
    let mut cur = goal;
    path.push(cur);
    while let Some(p) = parent[cur.0][cur.1] {
        path.push(p);
        cur = p;
    }
    path.reverse();
    (dist[goal.0][goal.1], path)
}

struct BestRoute {
    dist: usize,
    max_u: usize,
    seq: Vec<(usize, usize, usize)>,
}

fn is_better_route(cand_dist: usize, cand_seq: &[(usize, usize, usize)], cur: &BestRoute) -> bool {
    let cand_max_u = cand_seq.iter().map(|&(_, u, _)| u).max().unwrap_or(0);
    if cand_dist != cur.dist {
        return cand_dist < cur.dist;
    }
    if cand_max_u != cur.max_u {
        return cand_max_u > cur.max_u;
    }
    if cand_seq.len() != cur.seq.len() {
        return cand_seq.len() < cur.seq.len();
    }
    let cand_dev: i32 = cand_seq.iter().map(|&(_, _, v)| (v as i32 - 4).abs()).sum();
    let cur_dev: i32 = cur.seq.iter().map(|&(_, _, v)| (v as i32 - 4).abs()).sum();
    cand_dev < cur_dev
}

fn search_best_placements(
    grid: &mut [[TempleTile; 9]; 9],
    cards: &[RoomCard],
    used: &mut [bool],
    depth: usize,
    max_depth: usize,
    init_dist: usize,
    cur_seq: &mut Vec<(usize, usize, usize)>,
    best_improving: &mut BestRoute,
    best_turn: &mut BestRoute,
) {
    let (connected, mut frontier) = compute_connected_and_frontier(grid);
    let (d, _) = bfs_to_goal_from_frontier(grid, &connected, &frontier);

    if !cur_seq.is_empty() && d < usize::MAX {
        if d < init_dist && is_better_route(d, cur_seq, best_improving) {
            best_improving.dist = d;
            best_improving.max_u = cur_seq.iter().map(|&(_, u, _)| u).max().unwrap_or(0);
            best_improving.seq = cur_seq.clone();
        } else if d <= init_dist + 1 && is_better_route(d, cur_seq, best_turn) {
            best_turn.dist = d;
            best_turn.max_u = cur_seq.iter().map(|&(_, u, _)| u).max().unwrap_or(0);
            best_turn.seq = cur_seq.clone();
        }
    }

    if depth >= max_depth || d == 0 {
        return;
    }

    // Sort frontier cells by Manhattan distance to (8, 4) and keep the top 3 distinct cells
    frontier.sort_by_key(|&(fu, fv, _)| (8i32 - fu as i32).abs() + (fv as i32 - 4).abs());
    let mut top_entries: Vec<(usize, usize, u8)> = Vec::new();
    let mut distinct_cells: Vec<(usize, usize)> = Vec::with_capacity(3);
    for &(fu, fv, in_dir) in &frontier {
        if !distinct_cells.contains(&(fu, fv)) {
            if distinct_cells.len() >= 3 {
                continue;
            }
            distinct_cells.push((fu, fv));
        }
        top_entries.push((fu, fv, in_dir));
    }

    // ONLY Path cards can extend the main highway to Atziri; Content Rooms are dead-ends
    let mut seen_doors: Vec<u8> = Vec::new();
    for ci in 0..cards.len() {
        if used[ci] || !cards[ci].is_path || cards[ci].doors == 0 {
            continue;
        }
        let card = &cards[ci];
        if seen_doors.contains(&card.doors) {
            continue;
        }
        seen_doors.push(card.doors);

        let mut placed_on: Vec<(usize, usize)> = Vec::new();
        for &(fu, fv, in_dir) in &top_entries {
            if placed_on.contains(&(fu, fv)) {
                continue;
            }
            if (card.doors & in_dir) == 0 || (card.doors & !in_dir) == 0 {
                continue;
            }
            placed_on.push((fu, fv));

            let prev_tile = grid[fu][fv];
            grid[fu][fv].kind = TileKind::Path;
            grid[fu][fv].doors = card.doors;
            used[ci] = true;
            cur_seq.push((ci, fu, fv));

            search_best_placements(
                grid,
                cards,
                used,
                depth + 1,
                max_depth,
                init_dist,
                cur_seq,
                best_improving,
                best_turn,
            );

            cur_seq.pop();
            used[ci] = false;
            grid[fu][fv] = prev_tile;
        }
    }
}

pub fn build_synergy_tips(cards: &[RoomCard]) -> Vec<String> {
    let mut tips = Vec::new();
    for c in cards {
        if c.is_path {
            continue;
        }
        let kind = classify_room_card(&c.name, false);
        let tip = match kind {
            RoomKind::Guardhouse => format!(
                "{} (#{}): NO pegar a otra Guardhouse; ponla junto a Commander (T3=3), Armoury, Synthflesh o Spymaster",
                c.name,
                c.slot + 1
            ),
            RoomKind::Commander => format!(
                "{} (#{}): SOLO Path/Guardhouse (máx. 1 sin Spymaster); T3 con 3 Guardhouse",
                c.name,
                c.slot + 1
            ),
            RoomKind::Armoury => format!(
                "{} (#{}): junto a Bronzeworks/Alchemy o Guardhouse (máx. 1 Armoury y NO con Synthflesh)",
                c.name,
                c.slot + 1
            ),
            RoomKind::Bronzeworks => format!(
                "{} (#{}): junto a Armoury/Golem Works + energía de Generator (3-5 casillas)",
                c.name,
                c.slot + 1
            ),
            RoomKind::Generator => format!(
                "{} (#{}): conecta a Path/Sacrificial; da energía en radio 3/4/5 a Smithy/Synthflesh/Golem Works",
                c.name,
                c.slot + 1
            ),
            RoomKind::Spymaster => format!(
                "{} (#{}): junto a Path/Guardhouse (máx. 1 Spymaster, NO con Commander) -> Legion Barracks",
                c.name,
                c.slot + 1
            ),
            RoomKind::Synthflesh => format!(
                "{} (#{}): junto a Flesh Surgeon/Generator/Guardhouse (NO con Armoury) -> Transcendent Barracks",
                c.name,
                c.slot + 1
            ),
            RoomKind::FleshSurgeon => format!(
                "{} (#{}): SOLO Path o Synthflesh Lab (T2/T3 sube con Synthflesh)",
                c.name,
                c.slot + 1
            ),
            RoomKind::GolemWorks => format!(
                "{} (#{}): conecta a Path/Bronzeworks; T2=1 Generator, T3=2 Generators",
                c.name,
                c.slot + 1
            ),
            RoomKind::Alchemy => format!(
                "{} (#{}): junto a Thaumaturge (T2/T3) o Armoury (máx. 1 Alchemy por Armoury)",
                c.name,
                c.slot + 1
            ),
            RoomKind::Thaumaturge => format!(
                "{} (#{}): junto a Sacrificial (T2/T3), Alchemy o Corruption (máx. 1 por Corruption)",
                c.name,
                c.slot + 1
            ),
            RoomKind::Corruption => format!(
                "{} (#{}): junto a Sacrificial/Thaumaturge (T3 = doble corrupt con Architect's Orb)",
                c.name,
                c.slot + 1
            ),
            RoomKind::Sacrificial => format!(
                "{} (#{}): ÚNICA (máx. 1 por templo). Conecta a Path/Generator/Corruption/Thaumaturge",
                c.name,
                c.slot + 1
            ),
            RoomKind::SealedVault => format!(
                "{} (#{}): SOLO junto a un Path (+25% Rarity; se cierra al abrir el cofre)",
                c.name,
                c.slot + 1
            ),
            _ => format!("{} (#{}): colócala a 1 casilla de un Path sin bloquear Atziri", c.name, c.slot + 1),
        };
        tips.push(tip);
    }
    tips
}

pub fn solve_fastest_to_atziri(
    grid: &[[TempleTile; 9]; 9],
    cards: &[RoomCard],
    atziri_xy: (i32, i32),
) -> TemplePlan {
    let mut work_grid = *grid;
    let (init_conn, init_front) = compute_connected_and_frontier(&work_grid);
    let (init_dist, init_path) = bfs_to_goal_from_frontier(&work_grid, &init_conn, &init_front);

    let mut used = vec![false; cards.len()];
    let mut cur_seq = Vec::new();
    let mut best_improving = BestRoute {
        dist: init_dist,
        max_u: 0,
        seq: Vec::new(),
    };
    let mut best_turn = BestRoute {
        dist: usize::MAX,
        max_u: 0,
        seq: Vec::new(),
    };

    search_best_placements(
        &mut work_grid,
        cards,
        &mut used,
        0,
        4,
        init_dist,
        &mut cur_seq,
        &mut best_improving,
        &mut best_turn,
    );

    let best_seq = if !best_improving.seq.is_empty() {
        best_improving.seq
    } else {
        best_turn.seq
    };

    // Apply best_seq (Path-only highway) to build final route_points and highway steps
    let mut final_grid = *grid;
    let mut steps = Vec::new();
    for (idx, &(ci, u, v)) in best_seq.iter().enumerate() {
        let c = &cards[ci];
        let tile = grid[u][v];
        final_grid[u][v].kind = TileKind::Path;
        final_grid[u][v].doors = c.doors;
        steps.push(PlacementStep {
            step_num: idx + 1,
            card_slot: c.slot,
            card_name: format!("{} ({})", c.name, doors_label(c.doors)),
            card_doors: c.doors,
            is_side_room: false,
            card_x: c.screen_x,
            card_y: c.screen_y,
            target_u: u,
            target_v: v,
            target_x: tile.screen_x,
            target_y: tile.screen_y,
        });
    }

    let (post_conn, post_front) = compute_connected_and_frontier(&final_grid);
    let (post_dist, post_path) = bfs_to_goal_from_frontier(&final_grid, &post_conn, &post_front);

    let chosen_path = if !post_path.is_empty() { post_path } else { init_path };

    // Place Content Room cards on non-blocking side tiles (never on the golden Atziri route)
    // If PoE 2 green highlights are visible for the selected (single) card, use them as ground truth!
    let mut route_set: HashSet<(usize, usize)> = chosen_path.iter().copied().collect();
    route_set.insert((8, 4));
    let mut claimed: HashSet<(usize, usize)> = HashSet::new();
    for s in &steps {
        claimed.insert((s.target_u, s.target_v));
    }

    let has_green_highlights = (0..9usize)
        .any(|u| (0..9usize).any(|v| grid[u][v].kind == TileKind::Empty && grid[u][v].valid_green > 0));
    let use_live_green = has_green_highlights && cards.iter().filter(|c| !c.is_path).count() == 1;

    let mut placed_kinds: [[Option<RoomKind>; 9]; 9] = [[None; 9]; 9];
    for u in 0..9 {
        for v in 0..9 {
            placed_kinds[u][v] = match final_grid[u][v].kind {
                TileKind::Path => Some(RoomKind::Path),
                TileKind::Guardhouse => Some(RoomKind::Guardhouse),
                TileKind::Commander => Some(RoomKind::Commander),
                TileKind::ContentRoom => Some(RoomKind::Other),
                _ => None,
            };
        }
    }

    for c in cards {
        if c.is_path {
            continue;
        }
        let cand_kind = classify_room_card(&c.name, false);
        let is_guardhouse = cand_kind == RoomKind::Guardhouse;

        let mut best_cell: Option<(i32, usize, usize)> = None;
        for u in 0..9usize {
            for v in 0..9usize {
                if final_grid[u][v].kind != TileKind::Empty || claimed.contains(&(u, v)) {
                    continue;
                }
                let green = grid[u][v].valid_green;
                let on_route = route_set.contains(&(u, v));

                if use_live_green {
                    if green == 0 {
                        continue;
                    }
                    // Prefer bright green (synergy/upgrade) and tiles off the golden route
                    let mut score = if green >= 2 { 100 } else { 20 };
                    if !on_route {
                        score += 15;
                    }
                    let mut adj_guardhouse = false;
                    let mut adj_commander = false;
                    for &d in &ALL_DIRS {
                        let (du, dv) = dir_delta(d);
                        let nu = u as i32 + du;
                        let nv = v as i32 + dv;
                        if (0..9).contains(&nu) && (0..9).contains(&nv) {
                            match final_grid[nu as usize][nv as usize].kind {
                                TileKind::Guardhouse => adj_guardhouse = true,
                                TileKind::Commander => adj_commander = true,
                                _ => {}
                            }
                        }
                    }
                    if is_guardhouse && adj_commander {
                        score += 30;
                    }
                    if is_guardhouse && adj_guardhouse {
                        score -= 20;
                    }
                    score -= (v as i32 - 4).abs();
                    if best_cell.map_or(true, |(bs, _, _)| score > bs) {
                        best_cell = Some((score, u, v));
                    }
                    continue;
                }

                if on_route {
                    continue;
                }
                // Enforce complete PoE 2 T-R-T & Unique & same-type rules
                if violates_trt_or_unique(&final_grid, u, v, cand_kind, &placed_kinds) {
                    continue;
                }

                let mut score = 0i32;
                let mut has_anchor = false;
                for &d in &ALL_DIRS {
                    let (du, dv) = dir_delta(d);
                    let nu = u as i32 + du;
                    let nv = v as i32 + dv;
                    if (0..9).contains(&nu) && (0..9).contains(&nv) {
                        let (nu, nv) = (nu as usize, nv as usize);
                        let nb = final_grid[nu][nv];
                        match placed_kinds[nu][nv] {
                            Some(RoomKind::Path)
                                if post_conn[nu][nv] && (nb.doors & opp_dir(d)) != 0 =>
                            {
                                score += 10;
                                has_anchor = true;
                            }
                            Some(nr)
                                if nr != RoomKind::Path
                                    && nr != RoomKind::Other
                                    && is_neighbor_allowed(cand_kind, nr) =>
                            {
                                score += 35;
                                has_anchor = true;
                            }
                            _ => {}
                        }
                    }
                }

                if !has_anchor {
                    continue;
                }
                // Slight preference for staying closer to center/forward
                score -= (v as i32 - 4).abs();
                if best_cell.map_or(true, |(bs, _, _)| score > bs) {
                    best_cell = Some((score, u, v));
                }
            }
        }
        if let Some((_, u, v)) = best_cell {
            claimed.insert((u, v));
            placed_kinds[u][v] = Some(cand_kind);
            let tile = grid[u][v];
            steps.push(PlacementStep {
                step_num: steps.len() + 1,
                card_slot: c.slot,
                card_name: c.name.clone(),
                card_doors: DIR_ALL,
                is_side_room: true,
                card_x: c.screen_x,
                card_y: c.screen_y,
                target_u: u,
                target_v: v,
                target_x: tile.screen_x,
                target_y: tile.screen_y,
            });
        }
    }
    let mut route_points: Vec<(i32, i32)> = chosen_path
        .iter()
        .filter_map(|&(u, v)| {
            let t = grid[u][v];
            if t.screen_x > 0 && t.screen_y > 0 {
                Some((t.screen_x, t.screen_y))
            } else {
                None
            }
        })
        .collect();
    if route_points.is_empty() && grid[0][4].screen_x > 0 && grid[0][4].screen_y > 0 {
        route_points.push((grid[0][4].screen_x, grid[0][4].screen_y));
    }
    if atziri_xy.0 > 0 && atziri_xy.1 > 0 {
        route_points.push(atziri_xy);
    }

    let remaining_steps_to_atziri = if post_dist < usize::MAX {
        post_dist
    } else if init_dist < usize::MAX {
        init_dist
    } else {
        8
    };

    TemplePlan {
        steps,
        synergy_tips: build_synergy_tips(cards),
        route_points,
        remaining_steps_to_atziri,
        atziri_x: atziri_xy.0,
        atziri_y: atziri_xy.1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_grid() -> [[TempleTile; 9]; 9] {
        let mut g = [[TempleTile::default(); 9]; 9];
        for u in 0..9 {
            for v in 0..9 {
                g[u][v].screen_x = 1000 + (u as i32) * 55 - (v as i32) * 55;
                g[u][v].screen_y = 700 - (u as i32) * 47 - (v as i32) * 47;
            }
        }
        g
    }

    #[test]
    fn test_l_turn_card_is_not_placed_to_go_straight_ne() {
        let mut grid = empty_grid();
        // Straight highway connected up to (2,4) with NE exit open
        grid[0][4] = TempleTile { kind: TileKind::Path, doors: DIR_NE | DIR_NW, ..grid[0][4] };
        grid[1][4] = TempleTile { kind: TileKind::Path, doors: DIR_NE | DIR_SW, ..grid[1][4] };
        grid[2][4] = TempleTile { kind: TileKind::Path, doors: DIR_NE | DIR_SW, ..grid[2][4] };
        grid[7][3].kind = TileKind::Architect;

        let cards = vec![
            RoomCard {
                slot: 0,
                name: "Path".into(),
                is_path: true,
                doors: DIR_SW | DIR_SE, // L-turn: cannot go NE!
                screen_x: 295,
                screen_y: 256,
            },
            RoomCard {
                slot: 1,
                name: "Bronzeworks".into(),
                is_path: false,
                doors: DIR_ALL,
                screen_x: 295,
                screen_y: 370,
            },
            RoomCard {
                slot: 3,
                name: "Path".into(),
                is_path: true,
                doors: DIR_NE | DIR_SW, // Straight NE+SW!
                screen_x: 295,
                screen_y: 599,
            },
            RoomCard {
                slot: 5,
                name: "Guardhouse".into(),
                is_path: false,
                doors: DIR_ALL,
                screen_x: 295,
                screen_y: 828,
            },
        ];

        let plan = solve_fastest_to_atziri(&grid, &cards, (1627, 309));
        // Only Path NE+SW (slot 3) is placed on the main highway (3,4) with is_side_room == false.
        // L-turn SW+SE (slot 0) is NOT placed on (4,4), and Content Rooms are side rooms (is_side_room == true) off the highway!
        let path_steps: Vec<_> = plan.steps.iter().filter(|s| !s.is_side_room).collect();
        assert_eq!(path_steps.len(), 1);
        assert_eq!(path_steps[0].card_slot, 3);
        assert_eq!((path_steps[0].target_u, path_steps[0].target_v), (3, 4));
        assert!(plan.steps.iter().filter(|s| s.is_side_room).all(|s| s.target_v != 4 || s.target_u < 4));
        assert_eq!(plan.remaining_steps_to_atziri, 5); // (4,4)..(8,4)
        assert_eq!(plan.synergy_tips.len(), 2);
    }

    #[test]
    fn test_l_turn_only_bends_route_right_and_never_goes_straight() {
        let mut grid = empty_grid();
        grid[0][4] = TempleTile { kind: TileKind::Path, doors: DIR_NE, ..grid[0][4] };
        grid[1][4] = TempleTile { kind: TileKind::Path, doors: DIR_NE | DIR_SW, ..grid[1][4] };
        grid[2][4] = TempleTile { kind: TileKind::Path, doors: DIR_NE | DIR_SW, ..grid[2][4] };
        grid[3][4] = TempleTile { kind: TileKind::Path, doors: DIR_NE | DIR_SW, ..grid[3][4] };
        let cards = vec![
            RoomCard {
                slot: 0,
                name: "Path".into(),
                is_path: true,
                doors: DIR_SW | DIR_SE, // enters from SW (3,4)->(4,4), exits ONLY SE into (4,3)!
                screen_x: 295,
                screen_y: 256,
            },
            RoomCard {
                slot: 1,
                name: "Guardhouse".into(),
                is_path: false,
                doors: DIR_ALL,
                screen_x: 295,
                screen_y: 370,
            },
        ];

        let plan = solve_fastest_to_atziri(&grid, &cards, (1627, 309));
        let path_steps: Vec<_> = plan.steps.iter().filter(|s| !s.is_side_room).collect();
        assert_eq!(path_steps.len(), 1);
        assert_eq!(path_steps[0].card_slot, 0);
        assert_eq!((path_steps[0].target_u, path_steps[0].target_v), (4, 4));
        // Route must bend through (4,3), NEVER straight through (5,4)!
        let p43 = (grid[4][3].screen_x, grid[4][3].screen_y);
        let p54 = (grid[5][4].screen_x, grid[5][4].screen_y);
        assert!(plan.route_points.contains(&p43));
        assert!(!plan.route_points.contains(&p54));
    }

    #[test]
    fn test_content_rooms_never_block_highway_to_atziri() {
        let mut grid = empty_grid();
        grid[0][4] = TempleTile { kind: TileKind::Path, doors: DIR_NE, ..grid[0][4] };
        let cards = vec![
            RoomCard { slot: 0, name: "Bronzeworks".into(), is_path: false, doors: DIR_ALL, screen_x: 295, screen_y: 256 },
            RoomCard { slot: 1, name: "Commander's Chamber".into(), is_path: false, doors: DIR_ALL, screen_x: 295, screen_y: 370 },
            RoomCard { slot: 2, name: "Guardhouse".into(), is_path: false, doors: DIR_ALL, screen_x: 295, screen_y: 484 },
        ];

        let plan = solve_fastest_to_atziri(&grid, &cards, (1627, 309));
        // No Path cards => 0 highway steps; no Content Room may be placed on the golden route (1,4)..(8,4)
        assert!(plan.steps.iter().all(|s| s.is_side_room));
        assert!(plan.steps.iter().all(|s| s.target_v != 4));
    }

    #[test]
    fn test_guardhouse_never_placed_next_to_another_guardhouse() {
        let mut grid = empty_grid();
        grid[0][4] = TempleTile { kind: TileKind::Path, doors: DIR_NE, ..grid[0][4] };
        grid[2][7] = TempleTile { kind: TileKind::Guardhouse, ..grid[2][7] };
        grid[3][6] = TempleTile { kind: TileKind::Guardhouse, ..grid[3][6] };
        grid[3][7] = TempleTile { kind: TileKind::Commander, ..grid[3][7] };

        let cards = vec![RoomCard {
            slot: 0,
            name: "Guardhouse".into(),
            is_path: false,
            doors: DIR_ALL,
            screen_x: 218,
            screen_y: 404,
        }];

        let plan = solve_fastest_to_atziri(&grid, &cards, (1627, 309));
        assert_eq!(plan.steps.len(), 1);
        let pos = (plan.steps[0].target_u, plan.steps[0].target_v);
        // Must pick (3,8) or (4,7) next to Commander (3,7), NEVER (2,8) or (4,6) next to Guardhouse!
        assert!(
            pos == (3, 8) || pos == (4, 7),
            "expected Guardhouse next to Commander at (3,8) or (4,7), got {pos:?}"
        );
    }

    #[test]
    fn test_green_synergy_highlights_override_side_room_choice() {
        let mut grid = empty_grid();
        grid[0][4] = TempleTile { kind: TileKind::Path, doors: DIR_NE | DIR_SE, ..grid[0][4] };
        grid[0][3].valid_green = 1; // dim green
        grid[3][8].valid_green = 2; // bright green synergy!

        let cards = vec![RoomCard {
            slot: 0,
            name: "Guardhouse".into(),
            is_path: false,
            doors: DIR_ALL,
            screen_x: 218,
            screen_y: 404,
        }];

        let plan = solve_fastest_to_atziri(&grid, &cards, (1627, 309));
        assert_eq!(plan.steps.len(), 1);
        assert_eq!((plan.steps[0].target_u, plan.steps[0].target_v), (3, 8));
    }

    #[test]
    fn test_trt_and_unique_room_rules() {
        let mut grid = empty_grid();
        grid[2][5] = TempleTile { kind: TileKind::Guardhouse, ..grid[2][5] };
        let mut placed = [[None; 9]; 9];
        placed[2][5] = Some(RoomKind::Guardhouse);
        placed[2][6] = Some(RoomKind::Spymaster);

        // Spymaster + Commander on the same Guardhouse is forbidden
        assert!(violates_trt_or_unique(&grid, 3, 5, RoomKind::Commander, &placed));
        // Second Spymaster on the same Guardhouse is forbidden
        assert!(violates_trt_or_unique(&grid, 3, 5, RoomKind::Spymaster, &placed));
        // Armoury + Synthflesh on the same Guardhouse is forbidden
        placed[2][4] = Some(RoomKind::Armoury);
        assert!(violates_trt_or_unique(&grid, 3, 5, RoomKind::Synthflesh, &placed));
        // Second Sacrificial Chamber anywhere is forbidden
        placed[5][5] = Some(RoomKind::Sacrificial);
        assert!(violates_trt_or_unique(&grid, 0, 0, RoomKind::Sacrificial, &placed));
        // Sealed Vault only connects to Path
        assert!(!is_neighbor_allowed(RoomKind::SealedVault, RoomKind::Guardhouse));
        assert!(is_neighbor_allowed(RoomKind::SealedVault, RoomKind::Path));
    }
}
