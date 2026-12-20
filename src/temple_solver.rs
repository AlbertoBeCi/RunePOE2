use std::collections::VecDeque;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoomClass {
    Path,
    Guardhouse,
    Commander,
    Bronzeworks,
    Prosthetic,
    Generator,
    Spymaster,
    Armoury,
    Thaumaturge,
    GolemWorks,
    Alchemy,
    Other,
}

pub fn classify_room(name: &str, is_path: bool) -> RoomClass {
    if is_path {
        return RoomClass::Path;
    }
    let lower = name.to_lowercase();
    if lower.contains("guardhouse") || lower.contains("garrison") {
        RoomClass::Guardhouse
    } else if lower.contains("commander") {
        RoomClass::Commander
    } else if lower.contains("bronzeworks") || lower.contains("smithy") {
        RoomClass::Bronzeworks
    } else if lower.contains("prosthetic") || lower.contains("synthflesh") {
        RoomClass::Prosthetic
    } else if lower.contains("generator") || lower.contains("dynamo") {
        RoomClass::Generator
    } else if lower.contains("spymaster") {
        RoomClass::Spymaster
    } else if lower.contains("armoury") {
        RoomClass::Armoury
    } else if lower.contains("thaumaturge") {
        RoomClass::Thaumaturge
    } else if lower.contains("golem") {
        RoomClass::GolemWorks
    } else if lower.contains("alchemy") {
        RoomClass::Alchemy
    } else {
        RoomClass::Other
    }
}

pub fn rooms_can_connect(a: RoomClass, b: RoomClass) -> bool {
    if a == RoomClass::Path || b == RoomClass::Path {
        return true;
    }
    use RoomClass::*;
    let (x, y) = if (a as u8) <= (b as u8) { (a, b) } else { (b, a) };
    matches!(
        (x, y),
        (Guardhouse, Commander)
            | (Guardhouse, Prosthetic)
            | (Guardhouse, Armoury)
            | (Guardhouse, Spymaster)
            | (Commander, Spymaster)
            | (Commander, Armoury)
            | (Bronzeworks, Armoury)
            | (Bronzeworks, Generator)
            | (Bronzeworks, GolemWorks)
            | (Bronzeworks, Spymaster)
            | (Prosthetic, Generator)
            | (Prosthetic, GolemWorks)
            | (Generator, GolemWorks)
            | (Thaumaturge, Alchemy)
            | (Armoury, Alchemy)
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileKind {
    Empty,
    Path,
    ContentRoom,
    Architect,
}

#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct TempleTile {
    pub kind: TileKind,
    pub doors: u8,
    pub room_class: RoomClass,
    pub screen_x: i32,
    pub screen_y: i32,
}

impl Default for TempleTile {
    fn default() -> Self {
        Self {
            kind: TileKind::Empty,
            doors: 0,
            room_class: RoomClass::Path,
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
) -> ([[bool; 9]; 9], Vec<(usize, usize, u8, RoomClass)>) {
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
                    && rooms_can_connect(cur.room_class, next.room_class)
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
                        frontier.push((nu, nv, opp_dir(d), cur.room_class));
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
    frontier: &[(usize, usize, u8, RoomClass)],
) -> (usize, Vec<(usize, usize)>) {
    let goal = (8usize, 4usize);
    if connected[goal.0][goal.1] && (grid[goal.0][goal.1].doors & DIR_NE) != 0 {
        return (0, vec![goal]);
    }

    let mut dist = [[usize::MAX; 9]; 9];
    let mut parent: [[Option<(usize, usize)>; 9]; 9] = [[None; 9]; 9];
    let mut bq = VecDeque::new();

    for &(fu, fv, _, _) in frontier {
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

fn search_best_placements(
    grid: &mut [[TempleTile; 9]; 9],
    cards: &[RoomCard],
    used: &mut [bool],
    depth: usize,
    max_depth: usize,
    cur_dist: usize,
    cur_rooms: usize,
    cur_seq: &mut Vec<(usize, usize, usize)>,
    best_dist: &mut usize,
    best_rooms: &mut usize,
    best_seq: &mut Vec<(usize, usize, usize)>,
) {
    let (connected, mut frontier) = compute_connected_and_frontier(grid);
    let (d, _) = bfs_to_goal_from_frontier(grid, &connected, &frontier);

    if !cur_seq.is_empty() && d < *best_dist {
        *best_dist = d;
        *best_rooms = cur_rooms;
        *best_seq = cur_seq.clone();
    } else if !cur_seq.is_empty() && d == *best_dist && d < cur_dist {
        let cur_dev: i32 = cur_seq.iter().map(|&(_, _, v)| (v as i32 - 4).abs()).sum();
        let best_dev: i32 = best_seq.iter().map(|&(_, _, v)| (v as i32 - 4).abs()).sum();
        let cur_path_pos: usize = cur_seq
            .iter()
            .enumerate()
            .filter(|(_, &(ci, _, _))| cards[ci].is_path)
            .map(|(idx, _)| idx)
            .sum();
        let best_path_pos: usize = best_seq
            .iter()
            .enumerate()
            .filter(|(_, &(ci, _, _))| cards[ci].is_path)
            .map(|(idx, _)| idx)
            .sum();
        let better = cur_rooms < *best_rooms
            || (cur_rooms == *best_rooms
                && (cur_seq.len() < best_seq.len()
                    || (cur_seq.len() == best_seq.len()
                        && (cur_dev < best_dev
                            || (cur_dev == best_dev && cur_path_pos < best_path_pos)))));
        if better {
            *best_rooms = cur_rooms;
            *best_seq = cur_seq.clone();
        }
    }

    if depth >= max_depth || d == 0 {
        return;
    }

    // Sort frontier cells by Manhattan distance to (8, 4) and keep the top 3 distinct cells
    frontier.sort_by_key(|&(fu, fv, _, _)| (8i32 - fu as i32).abs() + (fv as i32 - 4).abs());
    let mut top_entries: Vec<(usize, usize, u8, RoomClass)> = Vec::new();
    let mut distinct_cells: Vec<(usize, usize)> = Vec::with_capacity(3);
    for &(fu, fv, in_dir, from_class) in &frontier {
        if !distinct_cells.contains(&(fu, fv)) {
            if distinct_cells.len() >= 3 {
                continue;
            }
            distinct_cells.push((fu, fv));
        }
        top_entries.push((fu, fv, in_dir, from_class));
    }

    let mut seen_kinds: Vec<(RoomClass, u8)> = Vec::new();
    for ci in 0..cards.len() {
        if used[ci] {
            continue;
        }
        let card = &cards[ci];
        if card.is_path && card.doors == 0 {
            continue;
        }
        let class = classify_room(&card.name, card.is_path);
        let card_doors = if card.is_path { card.doors } else { DIR_ALL };
        if seen_kinds.contains(&(class, card_doors)) {
            continue;
        }
        seen_kinds.push((class, card_doors));
        let next_rooms = if card.is_path { cur_rooms } else { cur_rooms + 1 };

        let mut placed_on: Vec<(usize, usize)> = Vec::new();
        for &(fu, fv, in_dir, from_class) in &top_entries {
            if placed_on.contains(&(fu, fv)) {
                continue;
            }
            if (card_doors & in_dir) == 0 || (card_doors & !in_dir) == 0 {
                continue;
            }
            if !rooms_can_connect(from_class, class) {
                continue;
            }
            placed_on.push((fu, fv));

            let prev_tile = grid[fu][fv];
            grid[fu][fv].kind = TileKind::Path;
            grid[fu][fv].doors = card_doors;
            grid[fu][fv].room_class = class;
            used[ci] = true;
            cur_seq.push((ci, fu, fv));

            search_best_placements(
                grid,
                cards,
                used,
                depth + 1,
                max_depth,
                cur_dist,
                next_rooms,
                cur_seq,
                best_dist,
                best_rooms,
                best_seq,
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
        let lower = c.name.to_lowercase();
        let tip = if lower.contains("guardhouse") || lower.contains("garrison") {
            format!("{} (#{}): ponla junto a Commander o Synthflesh/Spymaster", c.name, c.slot + 1)
        } else if lower.contains("commander") {
            format!("{} (#{}): ponla junto a Guardhouse para subir Tier", c.name, c.slot + 1)
        } else if lower.contains("bronzeworks") || lower.contains("smithy") {
            format!("{} (#{}): ponla en rango de Generator / Golem Works", c.name, c.slot + 1)
        } else if lower.contains("prosthetic") || lower.contains("synthflesh") {
            format!("{} (#{}): ponla junto a Guardhouse (Transcendent) o Generator", c.name, c.slot + 1)
        } else if lower.contains("generator") || lower.contains("dynamo") {
            format!("{} (#{}): energiza Bronzeworks/Prosthetic en 3-5 casillas", c.name, c.slot + 1)
        } else if lower.contains("spymaster") {
            format!("{} (#{}): potencia Guardhouse, Commander, Armoury y Bronzeworks", c.name, c.slot + 1)
        } else if lower.contains("thaumaturge") {
            format!("{} (#{}): potencia Corruption, Sacrificial y Sealed Vault", c.name, c.slot + 1)
        } else if lower.contains("golem") {
            format!("{} (#{}): sube Tier de Bronzeworks, Generator y Synthflesh", c.name, c.slot + 1)
        } else if lower.contains("armoury") {
            format!("{} (#{}): sube Guardhouse; mejora junto a Bronzeworks/Alchemy", c.name, c.slot + 1)
        } else {
            format!("{} (#{}): colócala a 1 casilla de tu ruta principal", c.name, c.slot + 1)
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
    let mut best_dist = init_dist;
    let mut best_rooms = usize::MAX;
    let mut best_seq = Vec::new();

    search_best_placements(
        &mut work_grid,
        cards,
        &mut used,
        0,
        5,
        init_dist,
        0,
        &mut cur_seq,
        &mut best_dist,
        &mut best_rooms,
        &mut best_seq,
    );

    // Apply best_seq to build final route_points and PlacementSteps
    let mut final_grid = *grid;
    let mut steps = Vec::new();
    for (idx, &(ci, u, v)) in best_seq.iter().enumerate() {
        let c = &cards[ci];
        let tile = grid[u][v];
        let placed_doors = if c.is_path { c.doors } else { DIR_ALL };
        final_grid[u][v].kind = TileKind::Path;
        final_grid[u][v].doors = placed_doors;
        final_grid[u][v].room_class = classify_room(&c.name, c.is_path);
        let label_name = if c.is_path {
            format!("{} ({})", c.name, doors_label(c.doors))
        } else {
            c.name.clone()
        };
        steps.push(PlacementStep {
            step_num: idx + 1,
            card_slot: c.slot,
            card_name: label_name,
            card_doors: placed_doors,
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
        // Bronzeworks (slot 1) -> Path NE+SW (slot 3) -> Guardhouse (slot 5) reaches 3 steps (rem=3),
        // because Path bridges Bronzeworks into Guardhouse. L-turn SW+SE (slot 0) is NEVER placed.
        assert_eq!(plan.steps.len(), 3);
        assert_eq!(plan.steps[1].card_slot, 3);
        assert_eq!((plan.steps[0].target_u, plan.steps[0].target_v), (3, 4));
        assert_eq!((plan.steps[1].target_u, plan.steps[1].target_v), (4, 4));
        assert_eq!((plan.steps[2].target_u, plan.steps[2].target_v), (5, 4));
        assert!(plan.steps.iter().all(|s| s.card_slot != 0));
        assert_eq!(plan.remaining_steps_to_atziri, 3); // (6,4)..(8,4)
        assert_eq!(plan.synergy_tips.len(), 2);
    }

    #[test]
    fn test_unrelated_content_rooms_never_chain_while_synergy_rooms_do() {
        let mut grid = empty_grid();
        grid[0][4] = TempleTile { kind: TileKind::Path, doors: DIR_NE, ..grid[0][4] };
        let cards = vec![
            RoomCard { slot: 0, name: "Bronzeworks".into(), is_path: false, doors: DIR_ALL, screen_x: 295, screen_y: 256 },
            RoomCard { slot: 1, name: "Commander's Chamber".into(), is_path: false, doors: DIR_ALL, screen_x: 295, screen_y: 370 },
            RoomCard { slot: 2, name: "Guardhouse".into(), is_path: false, doors: DIR_ALL, screen_x: 295, screen_y: 484 },
            RoomCard { slot: 3, name: "Prosthetic Research".into(), is_path: false, doors: DIR_ALL, screen_x: 295, screen_y: 598 },
        ];

        let plan = solve_fastest_to_atziri(&grid, &cards, (1627, 309));
        // Commander -> Guardhouse -> Prosthetic Research chain legally (3 steps), Bronzeworks is NOT chained!
        assert_eq!(plan.steps.len(), 3);
        assert!(plan.steps.iter().all(|s| s.card_slot != 0));
        assert_eq!(plan.remaining_steps_to_atziri, 5);
    }

    #[test]
    fn test_content_room_bridges_when_l_turn_is_incompatible() {
        let mut grid = empty_grid();
        grid[0][4] = TempleTile { kind: TileKind::Path, doors: DIR_NE, ..grid[0][4] };
        let cards = vec![
            RoomCard {
                slot: 0,
                name: "Path".into(),
                is_path: true,
                doors: DIR_NW | DIR_SE, // neither door is SW, cannot attach to (1,4) from (0,4)!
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
        assert_eq!(plan.steps.len(), 1);
        assert_eq!(plan.steps[0].card_slot, 1);
        assert_eq!((plan.steps[0].target_u, plan.steps[0].target_v), (1, 4));
    }

    #[test]
    fn test_l_turn_path_respects_exit_direction() {
        let mut grid = empty_grid();
        grid[0][4] = TempleTile { kind: TileKind::Path, doors: DIR_NE, ..grid[0][4] };
        let cards = vec![
            RoomCard {
                slot: 0,
                name: "Path".into(),
                is_path: true,
                doors: DIR_SW | DIR_SE, // enters from SW (0,4)->(1,4), exits ONLY SE into (1,3)!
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

        // Force using slot 0 first? Actually Guardhouse alone on (1,4) gets closer,
        // so test with only L-turn on (1,4) already placed on board!
        grid[1][4] = TempleTile { kind: TileKind::Path, doors: DIR_SW | DIR_SE, ..grid[1][4] };
        let plan = solve_fastest_to_atziri(&grid, &cards[1..], (1627, 309));
        assert_eq!(plan.steps.len(), 1);
        // Must connect to (1,3) via SE exit, NEVER (2,4)!
        assert_eq!((plan.steps[0].target_u, plan.steps[0].target_v), (1, 3));
    }
}
