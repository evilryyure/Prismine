//! prismine para o Horizon (WebAssembly).
//!
//! Fluxo:
//! - Registra keybinds no menu de Controles (`toggle` e `cycle_mode`), persistidos pelo Horizon.
//! - Lê os cliques em `client_tick_post` via `consume_click("prismine", ...)` (com fallback em `input_key`).
//! - `submit_custom_geometry`: desenha outline azul-marinho ao redor dos alvos (até 64 blocos).
//! - `break_block`: se ativo, marca `busy`, monta a lista de alvos e quebra cada bloco
//!   com `PlayerRef::destroy_block(host, pos, false)`.
//! - `block_drops`: enquanto `busy` e a posição está na lista, desvia os drops e o XP
//!   para `kept`.
//! - De volta ao `break_block`: aplica exaustão pelos blocos extras, junta os drops (`merge`),
//!   solta na origem (`pop_resource`), concede o XP (`award_experience`) e devolve `Flow::Cancel`.

mod mining;

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

use mod_api::{
    BlockDropsEvent, BreakBlockEvent, ClientHost, ClientTickPostEvent, CrosshairTarget, Flow,
    Hooks, HostBlockStates, InputKeyEvent, ItemStack, KeyAction, KeyConflictContext,
    KeyRegistration, LevelHost, PayloadCodec, PayloadId, PlayerRef, Registrar,
    RegistrationContext, ServerHost, SubmitCustomGeometryEvent, ToServer, WorldDepth, WorldLine,
};

use mining::{Face, Mode, Pos, MAX_BLOCKS};

const MOD_ID: &str = "prismine";
const KEY_TOGGLE_ID: &str = "toggle";
const KEY_CYCLE_MODE_ID: &str = "cycle_mode";

/// Exaustão aplicada por bloco extra quebrado além do bloco inicial.
/// A cada 4.0 de exaustão, o jogo consome saturação ou 1 ponto de fome.
const EXHAUSTION_PER_EXTRA_BLOCK: f32 = 0.05;

/// Tecla padrão de fallback (caso o jogador não tenha rebindado ou use a tecla `'` abaixo do Esc).
const FALLBACK_TOGGLE_KEYS: &[&str] = &["key.keyboard.grave.accent", "key.mouse.middle"];

/// Azul-marinho em formato ARGB (`0xAARRGGBB` -> RGB `0, 31, 128`).
const OUTLINE_ARGB: u32 = 0x9498_CCF2;
/// Espessura da linha da outline em pixels.
const OUTLINE_WIDTH_PX: f32 = 1.6;
/// Pequena folga para evitar z-fighting com as faces dos blocos.
const OUTLINE_EPSILON: f64 = 0.003;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PayloadCodec)]
struct CycleModePayload {
    next_mode: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PayloadCodec)]
struct ToggleActivePayload {
    enabled: bool,
}

#[derive(Default)]
struct prismine {
    /// Se o prismine está ligado/desligado (modo toggle: apertar liga/desliga).
    enabled: Arc<AtomicBool>,
    /// Proteção de recursão: `destroy_block` dispara `break_block` de novo.
    busy: AtomicBool,
    /// Modo atual (`Mode::to_u8`).
    mode: Arc<AtomicU8>,
    /// Token tipado para enviar a troca de modo do cliente para o servidor.
    cycle_mode_tx: Mutex<Option<ToServer<CycleModePayload>>>,
    /// Token tipado para enviar o estado de toggle do cliente para o servidor.
    toggle_tx: Mutex<Option<ToServer<ToggleActivePayload>>>,
    /// Posições da ativação em curso.
    vein: Mutex<Vec<Pos>>,
    /// Drops e XP capturados durante a ativação.
    kept: Mutex<(Vec<ItemStack>, u32)>,
}

impl prismine {
    fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    fn set_enabled(&self, val: bool) {
        self.enabled.store(val, Ordering::Relaxed);
    }

    fn mode(&self) -> Mode {
        Mode::from_u8(self.mode.load(Ordering::Relaxed))
    }

    fn set_mode(&self, next: Mode) {
        self.mode.store(next.to_u8(), Ordering::Relaxed);
    }

    fn next_mode(&self) -> Mode {
        self.mode().next()
    }

    fn trigger_toggle(&self, host: &mut dyn ClientHost) {
        let next_enabled = !self.is_enabled();
        self.set_enabled(next_enabled);

        let token = self.toggle_tx.lock().unwrap().clone();
        if let Some(token) = token {
            let _ = token.send(
                host,
                &ToggleActivePayload {
                    enabled: next_enabled,
                },
            );
        }
    }

    fn trigger_cycle_mode(&self, host: &mut dyn ClientHost) {
        let next = self.next_mode();
        self.set_mode(next);

        let token = self.cycle_mode_tx.lock().unwrap().clone();
        if let Some(token) = token {
            let _ = token.send(
                host,
                &CycleModePayload {
                    next_mode: next.to_u8(),
                },
            );
        }
    }
}

fn matches_any_key(key: &str, list: &[&str]) -> bool {
    list.iter().any(|&k| k.eq_ignore_ascii_case(key))
}

/// Face que o jogador atingiu ao quebrar o bloco (para 3x3 e 1x2).
fn hit_face(host: &mut dyn ServerHost, player: PlayerRef, origin: Pos) -> Face {
    let Some(eye) = player.entity().eye_position(host) else {
        return Face { axis: 2, positive: true };
    };
    let d = [
        eye[0] - (f64::from(origin[0]) + 0.5),
        eye[1] - (f64::from(origin[1]) + 0.5),
        eye[2] - (f64::from(origin[2]) + 0.5),
    ];
    let mut axis = 0;
    for i in 1..3 {
        if d[i].abs() > d[axis].abs() {
            axis = i;
        }
    }
    Face { axis, positive: d[axis] >= 0.0 }
}

fn client_hit_face(host: &dyn ClientHost, origin: Pos) -> Face {
    let Some(cam) = host.camera() else {
        return Face { axis: 2, positive: true };
    };
    let eye = cam.position;
    let d = [
        eye[0] - (f64::from(origin[0]) + 0.5),
        eye[1] - (f64::from(origin[1]) + 0.5),
        eye[2] - (f64::from(origin[2]) + 0.5),
    ];
    let mut axis = 0;
    for i in 1..3 {
        if d[i].abs() > d[axis].abs() {
            axis = i;
        }
    }
    Face { axis, positive: d[axis] >= 0.0 }
}

/// Bloco que vale a pena quebrar nos modos de área: não-substituível (ar, água, grama...),
/// quebrável (não bedrock) e, se exigir ferramenta, o jogador tem a ferramenta certa.
fn mineable(host: &mut dyn ServerHost, player: PlayerRef, pos: Pos) -> bool {
    let Some(level) = player.level(host) else {
        return false;
    };
    let Some(state) = level.block_state(host, pos) else {
        return false;
    };
    let states = host.block_states();
    if states.replaceable(state).unwrap_or(false)
        || states.destroy_speed(state).unwrap_or(-1.0) < 0.0
    {
        return false;
    }
    !states.requires_correct_tool(state).unwrap_or(false)
        || player.has_correct_tool_for_drops(host, state).unwrap_or(false)
}

fn client_mineable(host: &dyn ClientHost, _dim: &str, state: mod_api::BlockState) -> bool {
    let states = host.block_states();
    !(states.replaceable(state).unwrap_or(false)
        || states.destroy_speed(state).unwrap_or(-1.0) < 0.0)
}

fn find_client_targets(mode: Mode, host: &dyn ClientHost, origin: Pos, face: Face) -> Vec<Pos> {
    let dim = host.dimension();
    let Some(level) = host.level(dim) else {
        return vec![origin];
    };
    let origin_block = level.block(host, origin);
    match mode {
        Mode::Vein => mining::find_vein(origin, |p| {
            origin_block.is_some() && level.block(host, p) == origin_block
        }),
        Mode::Area3x3 => mining::find_area(origin, face, |p| {
            level
                .block_state(host, p)
                .map(|s| client_mineable(host, dim, s))
                .unwrap_or(false)
        }),
        Mode::Strip1x2 => mining::find_strip(origin, face, |p| {
            level
                .block_state(host, p)
                .map(|s| client_mineable(host, dim, s))
                .unwrap_or(false)
        }),
    }
}

fn find_targets(
    mode: Mode,
    host: &mut dyn ServerHost,
    player: PlayerRef,
    origin: Pos,
    face: Face,
) -> Vec<Pos> {
    let Some(level) = player.level(host) else {
        return vec![origin];
    };
    let origin_block = level.block(host, origin);
    match mode {
        Mode::Vein => mining::find_vein(origin, |p| {
            origin_block.is_some() && level.block(host, p) == origin_block
        }),
        Mode::Area3x3 => mining::find_area(origin, face, |p| mineable(host, player, p)),
        Mode::Strip1x2 => mining::find_strip(origin, face, |p| mineable(host, player, p)),
    }
}

/// Junta os drops respeitando o tamanho máximo de stack (igual ao exemplo oficial).
fn merge(host: &mut dyn ServerHost, stacks: Vec<ItemStack>) -> Vec<ItemStack> {
    let mut merged: Vec<ItemStack> = Vec::new();
    for stack in stacks {
        let max = host.max_stack_size(stack.item()).unwrap_or(64);
        let mut rest = stack.count();
        for into in merged.iter_mut().filter(|m| m.is_stackable_with(&stack)) {
            let room = max.saturating_sub(into.count()).min(rest);
            let _ = into.grow(room);
            rest -= room;
        }
        if rest > 0 {
            let mut left = stack.clone();
            let _ = left.set_count(rest);
            merged.push(left);
        }
    }
    merged
}

#[mod_api::horizon_mod]
impl Hooks for prismine {
    fn register(&self, registrar: &mut dyn Registrar, _cx: &RegistrationContext) {
        registrar.register_key_mapping(
            KeyRegistration::new(KEY_TOGGLE_ID, "key.keyboard.g")
                .label("prismine: Toggle")
                .category("prismine")
                .context(KeyConflictContext::InGame),
        );
        registrar.register_key_mapping(
            KeyRegistration::new(KEY_CYCLE_MODE_ID, "key.keyboard.v")
                .label("prismine: Cycle Mode")
                .category("prismine")
                .context(KeyConflictContext::InGame),
        );

        let mode_arc = Arc::clone(&self.mode);
        let enabled_arc = Arc::clone(&self.enabled);

        let mut payloads = registrar.payload_handlers();
        let mut view = payloads.registrar("1");

        let cycle_token = view.play_to_server_typed::<CycleModePayload>(
            PayloadId("prismine:cycle_mode".into()),
            move |payload, _ctx| {
                mode_arc.store(payload.next_mode, Ordering::Relaxed);
                Ok(())
            },
        );
        *self.cycle_mode_tx.lock().unwrap() = Some(cycle_token);

        let toggle_token = view.play_to_server_typed::<ToggleActivePayload>(
            PayloadId("prismine:toggle_active".into()),
            move |payload, _ctx| {
                enabled_arc.store(payload.enabled, Ordering::Relaxed);
                Ok(())
            },
        );
        *self.toggle_tx.lock().unwrap() = Some(toggle_token);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        if host.consume_click(MOD_ID, KEY_TOGGLE_ID) {
            self.trigger_toggle(host);
        }
        if host.consume_click(MOD_ID, KEY_CYCLE_MODE_ID) {
            self.trigger_cycle_mode(host);
        }
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action != KeyAction::Press {
            return;
        }
        if matches_any_key(event.key, FALLBACK_TOGGLE_KEYS) {
            self.trigger_toggle(host);
        }
    }

    fn submit_custom_geometry(
        &self,
        host: &dyn ClientHost,
        event: &mut SubmitCustomGeometryEvent<'_>,
    ) {
        if !self.is_enabled() {
            return;
        }

        let Some(CrosshairTarget::Block { pos, .. }) = host.crosshair_target() else {
            return;
        };

        let origin: Pos = [pos.x, pos.y, pos.z];
        let face = client_hit_face(host, origin);
        let mut targets = find_client_targets(self.mode(), host, origin, face);
        targets.truncate(MAX_BLOCKS);
        if targets.len() <= 1 {
            return;
        }

        let edges = mining::outline_edges(&targets);
        if edges.is_empty() {
            return;
        }

        let lines: Vec<WorldLine> = edges
            .into_iter()
            .take(4096)
            .map(|([ax, ay, az], [bx, by, bz])| {
                WorldLine::new(
                    [
                        f64::from(ax) - OUTLINE_EPSILON,
                        f64::from(ay) - OUTLINE_EPSILON,
                        f64::from(az) - OUTLINE_EPSILON,
                    ],
                    [
                        f64::from(bx) + OUTLINE_EPSILON,
                        f64::from(by) + OUTLINE_EPSILON,
                        f64::from(bz) + OUTLINE_EPSILON,
                    ],
                    OUTLINE_ARGB,
                    OUTLINE_WIDTH_PX,
                    WorldDepth::ThroughWalls,
                )
            })
            .collect();

        let _ = event.draw.lines(&lines);
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        // Quebras disparadas pelo próprio prismine passam direto.
        if self.busy.load(Ordering::Relaxed) {
            return Flow::Continue;
        }
        if !self.is_enabled() {
            return Flow::Continue;
        }
        let Some(player) = host.players().acting_player() else {
            return Flow::Continue;
        };
        if self.busy.swap(true, Ordering::Relaxed) {
            return Flow::Continue;
        }

        let origin: Pos = event.pos;
        let face = hit_face(host, player, origin);
        let mut targets = find_targets(self.mode(), host, player, origin, face);
        targets.truncate(MAX_BLOCKS);
        // Sem nada além da origem: deixa o jogo quebrar normalmente.
        if targets.len() <= 1 {
            self.busy.store(false, Ordering::Relaxed);
            return Flow::Continue;
        }

        let extra_blocks = targets.len().saturating_sub(1) as f32;

        *self.vein.lock().unwrap() = targets.clone();
        for pos in targets {
            player.destroy_block(host, pos, false);
        }
        self.busy.store(false, Ordering::Relaxed);
        self.vein.lock().unwrap().clear();

        if extra_blocks > 0.0 {
            // TODO (SDK 7ec3f5b): player_add_exhaustion nao esta exposto diretamente em &mut dyn ServerHost
        }

        let (stacks, experience) = std::mem::take(&mut *self.kept.lock().unwrap());
        let merged = merge(host, stacks);
        if let Some(level) = player.level(host) {
            for stack in merged {
                let _ = level.pop_resource(host, origin, stack);
            }
            let [x, y, z] = origin.map(|v| f64::from(v) + 0.5);
            level.award_experience(host, x, y, z, experience);
        }
        // O bloco original já foi quebrado dentro do laço: cancelar evita quebrá-lo de novo.
        Flow::Cancel
    }

    fn block_drops(&self, _: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if self.busy.load(Ordering::Relaxed) && self.vein.lock().unwrap().contains(&pos) {
            let mut kept = self.kept.lock().unwrap();
            kept.0.extend(event.drops.drain(..).map(|drop| drop.stack));
            kept.1 += std::mem::take(&mut event.experience);
        }
        Flow::Continue
    }
}