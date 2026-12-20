use std::collections::VecDeque;

pub const DIR_NE: u8 = 1; // +u
pub const DIR_SW: u8 = 2; // -u
pub const DIR_NW: u8 = 4; // +v
pub const DIR_SE: u8 = 8; // -v
pub const DIR_ALL: u8 = DIR_NE | DIR_SW | DIR_NW | DIR_SE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileKind {
    Empty,
    Occupied,
    Architect,
}

#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct TempleTile {
    pub kind: TileKind,
    pub doors: u8,
    pub screen_x: i32,
    pub screen_y: i32,
}

impl Default for TempleTile {
    fn default() -> Self {
        Self {
            kind: TileKind::Empty,
            doors: 0,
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
pub struct PlacementStep {
    pub step_num: usize,
    pub card_slot: usize,
    pub card_name: String,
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
    pub route_points: Vec<(i32, i32)>,
    pub remaining_steps_to_atziri: usize,
    pub atziri_x: i32,
    pub atziri_y: i32,
}

fn dir_between(from: (usize, usize), to: (usize, usize)) -> u8 {
    let du = to.0 as i32 - from.0 as i32;
    let dv = to.1 as i32 - from.1 as i32;
    match (du, dv) {
        (1, 0) => DIR_NE,
        (-1, 0) => DIR_SW,
        (0, 1) => DIR_NW,
        (0, -1) => DIR_SE,
        _ => 0,
    }
}

fn neighbors_ordered(u: usize, v: usize) -> Vec<(usize, usize)> {
    // Order NE (+u) first, then toward center v=4, so BFS prefers a straight center highway
    let mut out = Vec::with_capacity(4);
    if u + 1 < 9 {
        out.push((u + 1, v));
    }
    if v < 4 && v + 1 < 9 {
        out.push((u, v + 1));
    }
    if v > 4 && v > 0 {
        out.push((u, v - 1));
    }
    if v >= 4 && v > 0 {
        out.push((u, v - 1));
    }
    if v <= 4 && v + 1 < 9 {
        out.push((u, v + 1));
    }
    if u > 0 {
        out.push((u - 1, v));
    }
    // Deduplicate while preserving order
    let mut dedup = Vec::with_capacity(4);
    for p in out {
        if !dedup.contains(&p) {
            dedup.push(p);
        }
    }
    dedup
}

pub fn solve_fastest_to_atziri(
    grid: &[[TempleTile; 9]; 9],
    cards: &[RoomCard],
    atziri_xy: (i32, i32),
) -> TemplePlan {
    // 1. BFS from Entrance (0, 4) through Occupied tiles to find all connected tiles
    let mut connected = [[false; 9]; 9];
    let mut q = VecDeque::new();
    connected[0][4] = true;
    q.push_back((0usize, 4usize));

    while let Some((u, v)) = q.pop_front() {
        for (nu, nv) in neighbors_ordered(u, v) {
            if !connected[nu][nv] && grid[nu][nv].kind == TileKind::Occupied {
                connected[nu][nv] = true;
                q.push_back((nu, nv));
            }
        }
    }

    // 2. Multi-source BFS from all connected tiles to goal (8, 4) through Empty tiles
    let goal = (8usize, 4usize);
    let mut dist = [[usize::MAX; 9]; 9];
    let mut parent: [[Option<(usize, usize)>; 9]; 9] = [[None; 9]; 9];
    let mut bq = VecDeque::new();

    for u in 0..9 {
        for v in 0..9 {
            if connected[u][v] {
                dist[u][v] = 0;
                bq.push_back((u, v));
            }
        }
    }

    while let Some((u, v)) = bq.pop_front() {
        if (u, v) == goal {
            break;
        }
        let d = dist[u][v];
        for (nu, nv) in neighbors_ordered(u, v) {
            let passable = grid[nu][nv].kind == TileKind::Empty || (nu, nv) == goal;
            if passable && dist[nu][nv] == usize::MAX {
                dist[nu][nv] = d + 1;
                parent[nu][nv] = Some((u, v));
                bq.push_back((nu, nv));
            }
        }
    }

    // Reconstruct shortest empty-tile path from the connected frontier to (8, 4)
    let mut full_chain = Vec::new();
    if dist[goal.0][goal.1] < usize::MAX {
        let mut cur = goal;
        full_chain.push(cur);
        while let Some(p) = parent[cur.0][cur.1] {
            full_chain.push(p);
            if connected[p.0][p.1] {
                break;
            }
            cur = p;
        }
        full_chain.reverse();
    }

    // Separate anchor (first element if connected) from empty tiles to place
    let mut route_points = Vec::new();
    let mut empty_steps = Vec::new();
    for &(u, v) in &full_chain {
        let t = grid[u][v];
        if t.screen_x > 0 && t.screen_y > 0 {
            route_points.push((t.screen_x, t.screen_y));
        }
        if !connected[u][v] {
            empty_steps.push((u, v));
        }
    }
    if atziri_xy.0 > 0 && atziri_xy.1 > 0 {
        route_points.push(atziri_xy);
    }

    let remaining_steps_to_atziri = empty_steps.len();

    // 3. Greedily match available cards to the first steps of empty_steps
    let mut used = vec![false; cards.len()];
    let mut steps = Vec::new();
    let max_steps = cards.len().min(empty_steps.len()).min(4);

    for i in 0..max_steps {
        let (u, v) = empty_steps[i];
        let prev = if i == 0 {
            full_chain.first().copied().unwrap_or((0, 4))
        } else {
            empty_steps[i - 1]
        };
        let in_dir = dir_between((u, v), prev);
        let out_dir = if i + 1 < empty_steps.len() {
            dir_between((u, v), empty_steps[i + 1])
        } else if (u, v) == goal {
            DIR_NE
        } else {
            DIR_NE
        };
        let req_mask = in_dir | out_dir;

        // Score unused cards:
        // 4: PATH with exact 2-door match for req_mask
        // 3: PATH whose doors contain req_mask
        // 2: any other PATH
        // 1: non-PATH room card whose doors contain req_mask or any room card
        let best_card = (0..cards.len())
            .filter(|&ci| !used[ci])
            .max_by_key(|&ci| {
                let c = &cards[ci];
                let has_req = (c.doors & req_mask) == req_mask;
                if c.is_path && c.doors == req_mask {
                    (4u8, std::cmp::Reverse(ci))
                } else if c.is_path && has_req {
                    (3u8, std::cmp::Reverse(ci))
                } else if c.is_path {
                    (2u8, std::cmp::Reverse(ci))
                } else if has_req {
                    (1u8, std::cmp::Reverse(ci))
                } else {
                    (0u8, std::cmp::Reverse(ci))
                }
            });

        if let Some(ci) = best_card {
            used[ci] = true;
            let c = &cards[ci];
            let tile = grid[u][v];
            steps.push(PlacementStep {
                step_num: i + 1,
                card_slot: c.slot,
                card_name: c.name.clone(),
                card_x: c.screen_x,
                card_y: c.screen_y,
                target_u: u,
                target_v: v,
                target_x: tile.screen_x,
                target_y: tile.screen_y,
            });
        }
    }

    TemplePlan {
        steps,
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
    fn test_fastest_straight_path_and_card_preference() {
        let mut grid = empty_grid();
        grid[0][4].kind = TileKind::Occupied;
        grid[1][4].kind = TileKind::Occupied;
        grid[2][4].kind = TileKind::Occupied;
        grid[7][3].kind = TileKind::Architect;

        let cards = vec![
            RoomCard {
                slot: 0,
                name: "Path".into(),
                is_path: true,
                doors: DIR_NW | DIR_SE, // wrong turn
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
                slot: 2,
                name: "Path".into(),
                is_path: true,
                doors: DIR_NE | DIR_SW, // straight NE/SW!
                screen_x: 295,
                screen_y: 600,
            },
        ];

        let plan = solve_fastest_to_atziri(&grid, &cards, (1627, 309));
        assert_eq!(plan.remaining_steps_to_atziri, 6); // (3,4)..(8,4)
        assert_eq!(plan.steps.len(), 3);
        // Step 1 should pick slot 2 (straight NE+SW Path) for (3,4)
        assert_eq!(plan.steps[0].card_slot, 2);
        assert_eq!((plan.steps[0].target_u, plan.steps[0].target_v), (3, 4));
    }

    #[test]
    fn test_empty_hand_still_returns_route() {
        let mut grid = empty_grid();
        grid[0][4].kind = TileKind::Occupied;
        let plan = solve_fastest_to_atziri(&grid, &[], (1627, 309));
        assert_eq!(plan.remaining_steps_to_atziri, 8);
        assert!(plan.steps.is_empty());
        assert_eq!(plan.route_points.len(), 10); // (0,4)..(8,4) + atziri
    }
}
