//! Lógica pura de seleção de blocos e extração de arestas externas do Prismine.

use std::collections::{HashMap, HashSet, VecDeque};

/// Limite máximo de blocos quebrados/destacados por ativação.
pub const MAX_BLOCKS: usize = 64;

pub type Pos = [i32; 3];
pub type Vertex = [i32; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    /// Blocos conectados do mesmo tipo.
    #[default]
    Vein,
    /// Plano 3x3 perpendicular à face atingida.
    Area3x3,
    /// Origem + 1 bloco (1 de largura, 2 de comprimento/altura).
    Strip1x2,
}

impl Mode {
    pub fn next(self) -> Self {
        match self {
            Mode::Vein => Mode::Area3x3,
            Mode::Area3x3 => Mode::Strip1x2,
            Mode::Strip1x2 => Mode::Vein,
        }
    }

    pub fn to_u8(self) -> u8 {
        match self {
            Mode::Vein => 0,
            Mode::Area3x3 => 1,
            Mode::Strip1x2 => 2,
        }
    }

    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Mode::Area3x3,
            2 => Mode::Strip1x2,
            _ => Mode::Vein,
        }
    }
}

/// Face do bloco que o jogador atingiu: o eixo da normal e se ela aponta para o lado positivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Face {
    pub axis: usize, // 0 = X, 1 = Y, 2 = Z
    pub positive: bool,
}

impl Face {
    /// Direção em que o jogador está "cavando" (oposta à normal da face).
    fn dig(self) -> Pos {
        let mut d = [0; 3];
        d[self.axis] = if self.positive { -1 } else { 1 };
        d
    }
}

fn add(a: Pos, b: Pos) -> Pos {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Veinminer: BFS a partir de `origin` (primeiro da lista), vizinhança de 26 direções,
/// somente blocos para os quais `same` retorna `true`, no máximo `MAX_BLOCKS`.
pub fn find_vein(origin: Pos, mut same: impl FnMut(Pos) -> bool) -> Vec<Pos> {
    let mut found = vec![origin];
    let mut seen: HashSet<Pos> = HashSet::from([origin]);
    let mut queue = VecDeque::from([origin]);
    while let Some(at) = queue.pop_front() {
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if (dx, dy, dz) == (0, 0, 0) {
                        continue;
                    }
                    let next = add(at, [dx, dy, dz]);
                    if !seen.insert(next) || !same(next) {
                        continue;
                    }
                    found.push(next);
                    if found.len() >= MAX_BLOCKS {
                        return found;
                    }
                    queue.push_back(next);
                }
            }
        }
    }
    found
}

/// 3x3 no plano perpendicular à face atingida; a origem vem primeiro.
pub fn find_area(origin: Pos, face: Face, mut mineable: impl FnMut(Pos) -> bool) -> Vec<Pos> {
    let (u, v) = match face.axis {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    let mut found = vec![origin];
    for a in -1..=1 {
        for b in -1..=1 {
            if (a, b) == (0, 0) {
                continue;
            }
            let mut offset = [0; 3];
            offset[u] = a;
            offset[v] = b;
            let pos = add(origin, offset);
            if found.len() < MAX_BLOCKS && mineable(pos) {
                found.push(pos);
            }
        }
    }
    found
}

/// 1x2: a origem e mais um bloco. Em parede (X/Z) é o bloco de cima; ao cavar
/// para cima/baixo (Y) é o bloco seguinte na direção de escavação.
pub fn find_strip(origin: Pos, face: Face, mut mineable: impl FnMut(Pos) -> bool) -> Vec<Pos> {
    let step = if face.axis == 1 { face.dig() } else { [0, 1, 0] };
    let second = add(origin, step);
    let mut found = vec![origin];
    if mineable(second) {
        found.push(second);
    }
    found
}

/// Escolhe o buscador pelo modo. `same` é usado só no Veinminer; `mineable` nos outros.
pub fn find_targets(
    mode: Mode,
    origin: Pos,
    face: Face,
    same: impl FnMut(Pos) -> bool,
    mineable: impl FnMut(Pos) -> bool,
) -> Vec<Pos> {
    match mode {
        Mode::Vein => find_vein(origin, same),
        Mode::Area3x3 => find_area(origin, face, mineable),
        Mode::Strip1x2 => find_strip(origin, face, mineable),
    }
}

/// Retorna as arestas externas (em coordenadas inteiras de grade de blocos) do conjunto
/// de blocos selecionado: ignora faces internas entre dois blocos do conjunto e
/// desenha apenas as arestas de contorno (onde 1 ou 2 faces adjacentes estão abertas).
pub fn outline_edges(blocks: &[Pos]) -> Vec<(Vertex, Vertex)> {
    let set: HashSet<Pos> = blocks.iter().copied().collect();
    if set.is_empty() {
        return Vec::new();
    }

    // Cada face aberta é descrita por 4 arestas; uma aresta que aparece 4 vezes
    // numa mesma direção pertence a um canto interno fechado por 4 blocos (ex.: cubo 2x2x2).
    let mut edge_counts: HashMap<(Vertex, Vertex), u8> = HashMap::new();

    for &p in &set {
        let [x, y, z] = p;
        let has = |ox: i32, oy: i32, oz: i32| set.contains(&[x + ox, y + oy, z + oz]);

        // Face -X (x)
        if !has(-1, 0, 0) {
            add_quad_edges(&mut edge_counts, [
                ([x, y, z], [x, y + 1, z]),
                ([x, y + 1, z], [x, y + 1, z + 1]),
                ([x, y + 1, z + 1], [x, y, z + 1]),
                ([x, y, z + 1], [x, y, z]),
            ]);
        }
        // Face +X (x + 1)
        if !has(1, 0, 0) {
            add_quad_edges(&mut edge_counts, [
                ([x + 1, y, z], [x + 1, y, z + 1]),
                ([x + 1, y, z + 1], [x + 1, y + 1, z + 1]),
                ([x + 1, y + 1, z + 1], [x + 1, y + 1, z]),
                ([x + 1, y + 1, z], [x + 1, y, z]),
            ]);
        }
        // Face -Y (y)
        if !has(0, -1, 0) {
            add_quad_edges(&mut edge_counts, [
                ([x, y, z], [x + 1, y, z]),
                ([x + 1, y, z], [x + 1, y, z + 1]),
                ([x + 1, y, z + 1], [x, y, z + 1]),
                ([x, y, z + 1], [x, y, z]),
            ]);
        }
        // Face +Y (y + 1)
        if !has(0, 1, 0) {
            add_quad_edges(&mut edge_counts, [
                ([x, y + 1, z], [x, y + 1, z + 1]),
                ([x, y + 1, z + 1], [x + 1, y + 1, z + 1]),
                ([x + 1, y + 1, z + 1], [x + 1, y + 1, z]),
                ([x + 1, y + 1, z], [x, y + 1, z]),
            ]);
        }
        // Face -Z (z)
        if !has(0, 0, -1) {
            add_quad_edges(&mut edge_counts, [
                ([x, y, z], [x, y + 1, z]),
                ([x, y + 1, z], [x + 1, y + 1, z]),
                ([x + 1, y + 1, z], [x + 1, y, z]),
                ([x + 1, y, z], [x, y, z]),
            ]);
        }
        // Face +Z (z + 1)
        if !has(0, 0, 1) {
            add_quad_edges(&mut edge_counts, [
                ([x, y, z + 1], [x + 1, y, z + 1]),
                ([x + 1, y, z + 1], [x + 1, y + 1, z + 1]),
                ([x + 1, y + 1, z + 1], [x, y + 1, z + 1]),
                ([x, y + 1, z + 1], [x, y, z + 1]),
            ]);
        }
    }

    edge_counts
        .into_iter()
        .filter(|&(_, count)| count < 4)
        .map(|(edge, _)| edge)
        .collect()
}

fn add_quad_edges(counts: &mut HashMap<(Vertex, Vertex), u8>, edges: [(Vertex, Vertex); 4]) {
    for (a, b) in edges {
        let key = if a <= b { (a, b) } else { (b, a) };
        *counts.entry(key).or_insert(0) += 1;
    }
}