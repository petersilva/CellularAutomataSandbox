use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use rayon::prelude::*;

const GRID_WIDTH: usize = 640;
const GRID_HEIGHT: usize = 400;
const CELL_SIZE: f32 = 12.0;
const MIN_ZOOM: f32 = 0.05;
const MAX_ZOOM: f32 = 4.0;
const CELL_CONWAY_FLAG: u8 = 1;
const CELL_LANGTON_FLAG: u8 = 2;
const CELL_LISTED_FLAG: u8 = 4;
const CELL_CANDIDATE_FLAG: u8 = 8;
const CELL_DEAD: Color32 = Color32::from_rgb(28, 35, 46);
const CONWAY_COLOUR: Color32 = Color32::from_rgb(116, 218, 164);

#[derive(Clone, Copy, PartialEq, Eq)]
enum CreatureTool {
    Pattern(LifePattern),
    LangtonsAnt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LifePattern {
    Block,
    Beehive,
    Loaf,
    Blinker,
    Toad,
    Beacon,
    Pulsar,
    Glider,
    LightweightSpaceship,
    GosperGliderGun,
    RPentomino,
}

impl LifePattern {
    fn rows(self) -> &'static [&'static str] {
        match self {
            Self::Block => &["OO", "OO"],
            Self::Beehive => &[".OO.", "O..O", ".OO."],
            Self::Loaf => &[".OO.", "O..O", ".O.O", "..O."],
            Self::Blinker => &["OOO"],
            Self::Toad => &[".OOO", "OOO."],
            Self::Beacon => &["OO..", "OO..", "..OO", "..OO"],
            Self::Pulsar => &[
                "..OOO...OOO..",
                ".............",
                "O....O.O....O",
                "O....O.O....O",
                "O....O.O....O",
                "..OOO...OOO..",
                ".............",
                "..OOO...OOO..",
                "O....O.O....O",
                "O....O.O....O",
                "O....O.O....O",
                ".............",
                "..OOO...OOO..",
            ],
            Self::Glider => &[".O.", "..O", "OOO"],
            Self::LightweightSpaceship => &[".O..O", "O....", "O...O", ".OOOO"],
            Self::GosperGliderGun | Self::RPentomino => &[],
        }
    }
}

#[derive(Clone, Copy)]
enum Direction {
    Up,
    Right,
    Down,
    Left,
}

struct Ant {
    x: usize,
    y: usize,
    direction: Direction,
    alive: bool,
}

struct World {
    cells: Vec<u8>,
    alive_indices: Vec<usize>,
    next_alive_indices: Vec<usize>,
    candidates: Vec<usize>,
    ants: Vec<Ant>,
}

impl World {
    fn new() -> Self {
        Self {
            cells: vec![0; GRID_WIDTH * GRID_HEIGHT],
            alive_indices: Vec::new(),
            next_alive_indices: Vec::new(),
            candidates: Vec::new(),
            ants: Vec::new(),
        }
    }
}

struct LifeApp {
    world: World,
    selected_creature: Option<CreatureTool>,
    pattern_rotation: usize,
    pattern_mirrored: bool,
    wrap_at_edges: bool,
    zoom: f32,
    running: bool,
    generations_per_second: f32,
    generation: u64,
    last_tick: Instant,
    rng_state: u64,
}

impl Default for LifeApp {
    fn default() -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(1, |duration| duration.as_nanos() as u64);

        Self {
            world: World::new(),
            selected_creature: None,
            pattern_rotation: 0,
            pattern_mirrored: false,
            wrap_at_edges: true,
            zoom: 1.0,
            running: false,
            generations_per_second: 8.0,
            generation: 0,
            last_tick: Instant::now(),
            rng_state: seed.max(1),
        }
    }
}

impl World {
    fn step(&mut self, wrap_at_edges: bool) {
        self.step_conway(wrap_at_edges);
        self.step_ants(wrap_at_edges);
    }

    fn step_conway(&mut self, wrap_at_edges: bool) {
        self.candidates.clear();
        for &index in &self.alive_indices {
            if self.cells[index] & CELL_CONWAY_FLAG == 0 {
                continue;
            }

            let x = index % GRID_WIDTH;
            let y = index / GRID_WIDTH;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if let Some(neighbour_index) =
                        Self::neighbour_index(x, y, dx, dy, wrap_at_edges)
                    {
                        if self.cells[neighbour_index] & CELL_CANDIDATE_FLAG == 0 {
                            self.cells[neighbour_index] |= CELL_CANDIDATE_FLAG;
                            self.candidates.push(neighbour_index);
                        }
                    }
                }
            }
        }

        self.next_alive_indices.clear();
        let cells = &self.cells;
        if self.candidates.len() >= 4_096 {
            self.next_alive_indices
                .par_extend(self.candidates.par_iter().filter_map(|&index| {
                    Self::next_conway_alive(cells, index, wrap_at_edges).then_some(index)
                }));
        } else {
            self.next_alive_indices
                .extend(self.candidates.iter().filter_map(|&index| {
                    Self::next_conway_alive(cells, index, wrap_at_edges).then_some(index)
                }));
        }
        let next_conway_count = self.next_alive_indices.len();

        for &index in &self.alive_indices {
            if self.cells[index] & CELL_LANGTON_FLAG != 0 {
                self.next_alive_indices.push(index);
            }
        }

        for &index in &self.candidates {
            self.cells[index] &= !(CELL_CONWAY_FLAG | CELL_CANDIDATE_FLAG);
        }
        for &index in &self.next_alive_indices[..next_conway_count] {
            self.cells[index] |= CELL_CONWAY_FLAG;
        }
        for &index in &self.alive_indices {
            self.cells[index] &= !CELL_LISTED_FLAG;
        }
        for &index in &self.next_alive_indices {
            self.cells[index] |= CELL_LISTED_FLAG;
        }
        std::mem::swap(&mut self.alive_indices, &mut self.next_alive_indices);
        self.next_alive_indices.clear();
    }

    fn next_conway_alive(cells: &[u8], index: usize, wrap_at_edges: bool) -> bool {
        if cells[index] & CELL_LANGTON_FLAG != 0 {
            return false;
        }
        let x = index % GRID_WIDTH;
        let y = index / GRID_WIDTH;
        let mut neighbours = 0;
        for dy in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                if let Some(neighbour_index) = Self::neighbour_index(x, y, dx, dy, wrap_at_edges) {
                    neighbours += usize::from(cells[neighbour_index] & CELL_CONWAY_FLAG != 0);
                }
            }
        }

        let alive = cells[index] & CELL_CONWAY_FLAG != 0;
        (alive && matches!(neighbours, 2 | 3)) || (!alive && neighbours == 3)
    }

    fn neighbour_index(
        x: usize,
        y: usize,
        dx: isize,
        dy: isize,
        wrap_at_edges: bool,
    ) -> Option<usize> {
        let neighbour_x = x as isize + dx;
        let neighbour_y = y as isize + dy;
        if wrap_at_edges {
            let neighbour_x = neighbour_x.rem_euclid(GRID_WIDTH as isize) as usize;
            let neighbour_y = neighbour_y.rem_euclid(GRID_HEIGHT as isize) as usize;
            Some(neighbour_y * GRID_WIDTH + neighbour_x)
        } else if (0..GRID_WIDTH as isize).contains(&neighbour_x)
            && (0..GRID_HEIGHT as isize).contains(&neighbour_y)
        {
            Some(neighbour_y as usize * GRID_WIDTH + neighbour_x as usize)
        } else {
            None
        }
    }

    fn clear(&mut self) {
        self.cells.fill(0);
        self.alive_indices.clear();
        self.next_alive_indices.clear();
        self.candidates.clear();
        self.ants.clear();
    }

    fn randomise(&mut self, rng_state: &mut u64) {
        self.cells.fill(0);
        self.alive_indices.clear();
        self.next_alive_indices.clear();
        self.candidates.clear();
        for index in 0..self.cells.len() {
            // xorshift64: a tiny local PRNG keeps the app dependency-free.
            *rng_state ^= *rng_state << 13;
            *rng_state ^= *rng_state >> 7;
            *rng_state ^= *rng_state << 17;
            if *rng_state % 40 == 0 {
                self.set_conway_alive(index, true);
            }
        }
    }

    fn is_alive(&self, index: usize) -> bool {
        self.cells[index] & (CELL_CONWAY_FLAG | CELL_LANGTON_FLAG) != 0
    }

    fn set_conway_alive(&mut self, index: usize, alive: bool) {
        if alive {
            self.cells[index] &= !CELL_LANGTON_FLAG;
            self.cells[index] |= CELL_CONWAY_FLAG;
            if self.cells[index] & CELL_LISTED_FLAG == 0 {
                self.cells[index] |= CELL_LISTED_FLAG;
                self.alive_indices.push(index);
            }
        } else {
            self.cells[index] &= !CELL_CONWAY_FLAG;
        }
    }

    fn set_langton_alive(&mut self, index: usize, alive: bool) {
        if alive {
            self.cells[index] &= !CELL_CONWAY_FLAG;
            self.cells[index] |= CELL_LANGTON_FLAG;
            if self.cells[index] & CELL_LISTED_FLAG == 0 {
                self.cells[index] |= CELL_LISTED_FLAG;
                self.alive_indices.push(index);
            }
        } else {
            self.cells[index] &= !(CELL_CONWAY_FLAG | CELL_LANGTON_FLAG);
        }
    }

    fn toggle_tile(&mut self, index: usize) {
        if self.is_alive(index) {
            self.set_langton_alive(index, false);
        } else {
            self.set_conway_alive(index, true);
        }
    }

    fn place_creature(
        &mut self,
        tool: CreatureTool,
        x: usize,
        y: usize,
        rotation: usize,
        mirrored: bool,
    ) {
        match tool {
            CreatureTool::Pattern(pattern) => self.place_pattern(pattern, x, y, rotation, mirrored),
            CreatureTool::LangtonsAnt => {
                let direction = match rotation % 4 {
                    0 => Direction::Up,
                    1 => Direction::Right,
                    2 => Direction::Down,
                    _ => Direction::Left,
                };
                self.ants.push(Ant {
                    x,
                    y,
                    direction,
                    alive: true,
                });
            }
        }
    }

    fn place_pattern(
        &mut self,
        pattern: LifePattern,
        x: usize,
        y: usize,
        rotation: usize,
        mirrored: bool,
    ) {
        let (width, height, points) = Self::pattern_points(pattern);
        for (point_x, point_y) in points {
            let point_x = if mirrored {
                width - 1 - point_x
            } else {
                point_x
            };
            let (rotated_x, rotated_y) = match rotation % 4 {
                0 => (point_x, point_y),
                1 => (height - 1 - point_y, point_x),
                2 => (width - 1 - point_x, height - 1 - point_y),
                _ => (point_y, width - 1 - point_x),
            };
            if x + rotated_x < GRID_WIDTH && y + rotated_y < GRID_HEIGHT {
                self.set_conway_alive((y + rotated_y) * GRID_WIDTH + x + rotated_x, true);
            }
        }
    }

    fn pattern_points(pattern: LifePattern) -> (usize, usize, Vec<(usize, usize)>) {
        if pattern == LifePattern::GosperGliderGun {
            // Gosper glider gun in run-length encoding (36 × 9).
            let mut cell_x = 0;
            let mut cell_y = 0;
            let mut run_length = 0;
            let mut points = Vec::new();
            for byte in b"24bo$22bobo$12b2o6b2o12b2o$11bo3bo4b2o12b2o$2o8bo5bo3b2o$2o8bo3bob2o4bobo$10bo5bo7bo$11bo3bo$12b2o!" {
                match byte {
                    b'0'..=b'9' => {
                        run_length = run_length * 10 + usize::from(byte - b'0');
                    }
                    b'b' | b'o' => {
                        let length = if run_length == 0 { 1 } else { run_length };
                        for _ in 0..length {
                            if *byte == b'o' {
                                points.push((cell_x, cell_y));
                            }
                            cell_x += 1;
                        }
                        run_length = 0;
                    }
                    b'$' => {
                        cell_y += if run_length == 0 { 1 } else { run_length };
                        cell_x = 0;
                        run_length = 0;
                    }
                    b'!' => break,
                    _ => {}
                }
            }
            return (36, 9, points);
        }

        let rows: &[&str] = if pattern == LifePattern::RPentomino {
            &[".OO", "OO.", ".O."]
        } else {
            pattern.rows()
        };
        let width = rows.iter().map(|row| row.len()).max().unwrap_or(0);
        let height = rows.len();
        let mut points = Vec::new();
        for (dy, row) in rows.iter().enumerate() {
            for (dx, cell) in row.bytes().enumerate() {
                if cell == b'O' {
                    points.push((dx, dy));
                }
            }
        }
        (width, height, points)
    }

    fn step_ants(&mut self, wrap_at_edges: bool) {
        for ant_index in 0..self.ants.len() {
            if !self.ants[ant_index].alive {
                continue;
            }
            let (x, y, direction) = {
                let ant = &self.ants[ant_index];
                (ant.x, ant.y, ant.direction)
            };
            let index = y * GRID_WIDTH + x;
            let was_alive = self.is_alive(index);
            self.set_langton_alive(index, !was_alive);
            let ant = &mut self.ants[ant_index];
            if was_alive {
                ant.direction = match direction {
                    Direction::Up => Direction::Left,
                    Direction::Left => Direction::Down,
                    Direction::Down => Direction::Right,
                    Direction::Right => Direction::Up,
                };
            } else {
                ant.direction = match direction {
                    Direction::Up => Direction::Right,
                    Direction::Right => Direction::Down,
                    Direction::Down => Direction::Left,
                    Direction::Left => Direction::Up,
                };
            }

            let next_position = match ant.direction {
                Direction::Up if y > 0 => Some((x, y - 1)),
                Direction::Up if wrap_at_edges => Some((x, GRID_HEIGHT - 1)),
                Direction::Right if x + 1 < GRID_WIDTH => Some((x + 1, y)),
                Direction::Right if wrap_at_edges => Some((0, y)),
                Direction::Down if y + 1 < GRID_HEIGHT => Some((x, y + 1)),
                Direction::Down if wrap_at_edges => Some((x, 0)),
                Direction::Left if x > 0 => Some((x - 1, y)),
                Direction::Left if wrap_at_edges => Some((GRID_WIDTH - 1, y)),
                _ => None,
            };
            if let Some((next_x, next_y)) = next_position {
                ant.x = next_x;
                ant.y = next_y;
            } else {
                ant.alive = false;
            }
        }
    }
}

impl LifeApp {
    fn step(&mut self) {
        self.world.step(self.wrap_at_edges);
        self.generation += 1;
    }

    fn clear(&mut self) {
        self.world.clear();
        self.generation = 0;
    }

    fn randomise(&mut self) {
        self.world.randomise(&mut self.rng_state);
        self.generation = 0;
    }

    fn set_alive(&mut self, index: usize, alive: bool) {
        self.world.set_conway_alive(index, alive);
    }

    fn toggle_tile(&mut self, index: usize) {
        self.world.toggle_tile(index);
    }

    fn cell_from_pointer(board: Rect, position: Pos2, cell_size: f32) -> Option<(usize, usize)> {
        if !board.contains(position) {
            return None;
        }
        let x = ((position.x - board.left()) / cell_size).floor() as usize;
        let y = ((position.y - board.top()) / cell_size).floor() as usize;
        (x < GRID_WIDTH && y < GRID_HEIGHT).then_some((x, y))
    }

    fn place_creature(&mut self, tool: CreatureTool, x: usize, y: usize) {
        self.world
            .place_creature(tool, x, y, self.pattern_rotation, self.pattern_mirrored);
    }
}

fn langton_colour() -> Color32 {
    Color32::from_rgb(
        255 - CONWAY_COLOUR.r(),
        255 - CONWAY_COLOUR.g(),
        255 - CONWAY_COLOUR.b(),
    )
}

fn pattern_button(
    ui: &mut egui::Ui,
    selected_creature: &mut Option<CreatureTool>,
    pattern: LifePattern,
    label: &str,
) {
    ui.selectable_value(
        selected_creature,
        Some(CreatureTool::Pattern(pattern)),
        label,
    );
}

impl eframe::App for LifeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.running {
            let tick = Duration::from_secs_f64(1.0 / f64::from(self.generations_per_second));
            let now = Instant::now();
            let elapsed = now.duration_since(self.last_tick);
            let due = (elapsed.as_secs_f64() / tick.as_secs_f64()).floor() as u64;
            let steps = due.min(1_000) as u32;
            for _ in 0..steps {
                self.step();
            }
            if due > 1_000 {
                self.last_tick = now;
            } else if steps > 0 {
                self.last_tick += tick * steps;
            }
        }

        let mut toggle_running = false;
        let mut clear = false;
        let mut randomise = false;
        let mut single_step = false;
        ctx.input(|input| {
            toggle_running = input.key_pressed(egui::Key::Space);
            clear = input.key_pressed(egui::Key::C);
            randomise = input.key_pressed(egui::Key::R);
            single_step = input.key_pressed(egui::Key::N);
        });
        if toggle_running {
            self.running = !self.running;
            self.last_tick = Instant::now();
        }
        if clear {
            self.clear();
        }
        if randomise {
            self.randomise();
        }
        if single_step && !self.running {
            self.step();
        }

        egui::TopBottomPanel::top("simulation_toolbar").show(ctx, |ui| {
            let application_width = ui.available_width();
            ui.horizontal(|ui| {
                let play_label = if self.running { "Pause" } else { "Play" };
                if ui.button(play_label).clicked() {
                    self.running = !self.running;
                    self.last_tick = Instant::now();
                }
                if ui.button("Step").clicked() {
                    self.step();
                    self.last_tick = Instant::now();
                }
                if ui.button("Randomise").clicked() {
                    self.randomise();
                }
                if ui.button("Clear").clicked() {
                    self.clear();
                }

                let reserve_for_generation = 150.0;
                let remaining_for_slider =
                    (ui.available_width() - reserve_for_generation).max(80.0);
                let speed_width = (application_width * 0.5).min(remaining_for_slider);
                ui.add_sized(
                    [speed_width, ui.spacing().interact_size.y],
                    egui::Slider::new(&mut self.generations_per_second, 1.0..=100_000.0)
                        .logarithmic(true)
                        .suffix(" gen/s"),
                )
                .on_hover_text("Simulation speed (logarithmic)");

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("Generation: {}", self.generation));
                });
            });
        });

        egui::SidePanel::right("creature_palette")
            .default_width(220.0)
            .resizable(false)
            .show(ctx, |ui| {
                ui.heading("Placement orientation");
                ui.horizontal(|ui| {
                    ui.label("Rotation:");
                    egui::ComboBox::from_id_salt("pattern_rotation")
                        .selected_text(format!("{}°", self.pattern_rotation * 90))
                        .show_ui(ui, |ui| {
                            for rotation in 0..4 {
                                ui.selectable_value(
                                    &mut self.pattern_rotation,
                                    rotation,
                                    format!("{}°", rotation * 90),
                                );
                            }
                        });
                });
                ui.checkbox(&mut self.pattern_mirrored, "Flip horizontally");
                ui.label("Rotation applies to patterns and ant heading; flip applies to patterns.");
                ui.checkbox(&mut self.wrap_at_edges, "Wrap at edges");
                ui.label(if self.wrap_at_edges {
                    "Conway and the ant both wrap around the board."
                } else {
                    "Conway uses dead edges; the ant stops at the edge."
                });
                ui.separator();

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.colored_label(CONWAY_COLOUR, "■");
                            ui.label("Conway");
                            ui.colored_label(langton_colour(), "■");
                            ui.label("Langton");
                        });
                        ui.label(
                            "Langton tiles are immune to Conway; ants treat either live tile as live.",
                        );
                        ui.separator();
                        ui.heading("Creatures");
                        ui.label("Select one, then click the board to place it.");
                        ui.add_space(8.0);
                        ui.selectable_value(&mut self.selected_creature, None, "Draw cells");

                        ui.separator();
                        ui.heading("Still lifes");
                        pattern_button(
                            ui,
                            &mut self.selected_creature,
                            LifePattern::Block,
                            "Block",
                        );
                        pattern_button(
                            ui,
                            &mut self.selected_creature,
                            LifePattern::Beehive,
                            "Beehive",
                        );
                        pattern_button(
                            ui,
                            &mut self.selected_creature,
                            LifePattern::Loaf,
                            "Loaf",
                        );

                        ui.separator();
                        ui.heading("Oscillators");
                        pattern_button(
                            ui,
                            &mut self.selected_creature,
                            LifePattern::Blinker,
                            "Blinker",
                        );
                        pattern_button(
                            ui,
                            &mut self.selected_creature,
                            LifePattern::Toad,
                            "Toad",
                        );
                        pattern_button(
                            ui,
                            &mut self.selected_creature,
                            LifePattern::Beacon,
                            "Beacon",
                        );
                        pattern_button(
                            ui,
                            &mut self.selected_creature,
                            LifePattern::Pulsar,
                            "Pulsar",
                        );

                        ui.separator();
                        ui.heading("Spaceships");
                        pattern_button(
                            ui,
                            &mut self.selected_creature,
                            LifePattern::Glider,
                            "Glider",
                        );
                        pattern_button(
                            ui,
                            &mut self.selected_creature,
                            LifePattern::LightweightSpaceship,
                            "Lightweight spaceship",
                        );

                        ui.separator();
                        ui.heading("Other patterns");
                        pattern_button(
                            ui,
                            &mut self.selected_creature,
                            LifePattern::GosperGliderGun,
                            "Gosper glider gun",
                        );
                        pattern_button(
                            ui,
                            &mut self.selected_creature,
                            LifePattern::RPentomino,
                            "R-pentomino",
                        );

                        ui.separator();
                        ui.heading("Agent");
                        ui.selectable_value(
                            &mut self.selected_creature,
                            Some(CreatureTool::LangtonsAnt),
                            "Langton's Ant",
                        );
                        ui.label(
                            "Turns right on dead cells, left on live cells, then flips the cell.",
                        );
                        ui.label("Ants create Langton tiles on dead cells.");
                        ui.add_space(12.0);
                        ui.label(format!("Ants on this board: {}", self.world.ants.len()));
                    });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.heading("Cellular Automata Sandbox: Conway vs. Langton");
                ui.label("A tiny universe, one generation at a time.");
            });
            ui.add_space(12.0);

            ui.add_space(8.0);
            if self.selected_creature.is_none() {
                ui.label("Click a cell to toggle it; click and drag to paint living cells.");
            } else {
                ui.label("Click the board to place the selected creature.");
            }

            ui.label(format!(
                "Board: {GRID_WIDTH} × {GRID_HEIGHT} cells. Ctrl+scroll to zoom; use the bars to pan."
            ));
            let mut fit_board = false;
            ui.horizontal(|ui| {
                ui.label("Zoom");
                if ui.button("−").clicked() {
                    self.zoom = (self.zoom / 1.2).clamp(MIN_ZOOM, MAX_ZOOM);
                }
                if ui.button("+").clicked() {
                    self.zoom = (self.zoom * 1.2).clamp(MIN_ZOOM, MAX_ZOOM);
                }
                ui.add(
                    egui::Slider::new(&mut self.zoom, MIN_ZOOM..=MAX_ZOOM)
                        .logarithmic(true)
                        .show_value(false)
                        .suffix("×"),
                );
                ui.label(format!("{:.0}%", self.zoom * 100.0));
                fit_board = ui.button("Fit board").clicked();
            });
            let viewport_size = ui.available_size();
            if fit_board {
                // Leave room for the scroll bars so the fitted board has no
                // residual scrolling caused by the bars themselves.
                let fit_size = (viewport_size - Vec2::splat(20.0)).max(Vec2::splat(1.0));
                let fit_zoom = (fit_size.x / (GRID_WIDTH as f32 * CELL_SIZE))
                    .min(fit_size.y / (GRID_HEIGHT as f32 * CELL_SIZE));
                self.zoom = fit_zoom.clamp(MIN_ZOOM, MAX_ZOOM);
            }
            let cell_size = CELL_SIZE * self.zoom;
            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let board_size = Vec2::new(
                        GRID_WIDTH as f32 * cell_size,
                        GRID_HEIGHT as f32 * cell_size,
                    );
                    let (board, response) =
                        ui.allocate_exact_size(board_size, Sense::click_and_drag());

                    if response.hovered() {
                        let (control_held, scroll_delta) = ctx.input(|input| {
                            (input.modifiers.ctrl, input.raw_scroll_delta.y)
                        });
                        if control_held && scroll_delta != 0.0 {
                            self.zoom = (self.zoom * (scroll_delta * 0.005).exp())
                                .clamp(MIN_ZOOM, MAX_ZOOM);
                            ctx.input_mut(|input| input.smooth_scroll_delta = Vec2::ZERO);
                            ctx.request_repaint();
                        }
                    }

                    if let Some(position) = response.interact_pointer_pos() {
                        if let Some((x, y)) =
                            Self::cell_from_pointer(board, position, cell_size)
                        {
                            if let Some(tool) = self.selected_creature {
                                if response.clicked() {
                                    self.place_creature(tool, x, y);
                                }
                            } else if response.drag_started() || response.dragged() {
                                self.set_alive(y * GRID_WIDTH + x, true);
                            } else if response.clicked() {
                                let index = y * GRID_WIDTH + x;
                                self.toggle_tile(index);
                            }
                        }
                    }

                    let painter = ui.painter_at(board);
                    painter.rect_filled(board, 4.0, CELL_DEAD);
                    let clip = board.intersect(ui.clip_rect());
                    let min_x = (((clip.left() - board.left()) / cell_size).floor() as usize)
                        .min(GRID_WIDTH);
                    let max_x = (((clip.right() - board.left()) / cell_size).ceil() as usize)
                        .min(GRID_WIDTH);
                    let min_y = (((clip.top() - board.top()) / cell_size).floor() as usize)
                        .min(GRID_HEIGHT);
                    let max_y = (((clip.bottom() - board.top()) / cell_size).ceil() as usize)
                        .min(GRID_HEIGHT);

                    for y in min_y..max_y {
                        for x in min_x..max_x {
                            let index = y * GRID_WIDTH + x;
                            let cell_state = self.world.cells[index];
                            if cell_state & (CELL_CONWAY_FLAG | CELL_LANGTON_FLAG) != 0 {
                                let cell = Rect::from_min_size(
                                    Pos2::new(
                                        board.left() + x as f32 * cell_size,
                                        board.top() + y as f32 * cell_size,
                                    ),
                                    Vec2::splat(cell_size),
                                );
                                let colour = if cell_state & CELL_LANGTON_FLAG != 0 {
                                    langton_colour()
                                } else {
                                    CONWAY_COLOUR
                                };
                                painter.rect_filled(
                                    cell.shrink((cell_size * 0.1).min(0.7)),
                                    1.5,
                                    colour,
                                );
                                if cell_state & CELL_LANGTON_FLAG != 0 && cell_size >= 3.0 {
                                    painter.rect_filled(
                                        cell.shrink(cell_size * 0.28),
                                        1.0,
                                        CONWAY_COLOUR,
                                    );
                                }
                            }
                        }
                    }

                    for ant in self.world.ants.iter().filter(|ant| ant.alive) {
                        let centre = Pos2::new(
                            board.left() + (ant.x as f32 + 0.5) * cell_size,
                            board.top() + (ant.y as f32 + 0.5) * cell_size,
                        );
                        if clip.contains(centre) {
                            let radius = (cell_size * 0.36).max(0.5);
                            painter.circle_filled(centre, radius, CONWAY_COLOUR);
                            painter.circle_stroke(
                                centre,
                                radius,
                                Stroke::new(1.0_f32, Color32::WHITE),
                            );
                            let direction = match ant.direction {
                                Direction::Up => Vec2::new(0.0, -radius),
                                Direction::Right => Vec2::new(radius, 0.0),
                                Direction::Down => Vec2::new(0.0, radius),
                                Direction::Left => Vec2::new(-radius, 0.0),
                            };
                            painter.line_segment(
                                [centre, centre + direction],
                                Stroke::new(1.0_f32, Color32::from_rgb(19, 24, 33)),
                            );
                            }
                    }

                    if cell_size >= 4.0 {
                        let grid_stroke = Stroke::new(0.5_f32, Color32::from_rgb(39, 47, 60));
                        for x in min_x..=max_x {
                            let px = board.left() + x as f32 * cell_size;
                            painter.line_segment(
                                [Pos2::new(px, board.top()), Pos2::new(px, board.bottom())],
                                grid_stroke,
                            );
                        }
                        for y in min_y..=max_y {
                            let py = board.top() + y as f32 * cell_size;
                            painter.line_segment(
                                [Pos2::new(board.left(), py), Pos2::new(board.right(), py)],
                                grid_stroke,
                            );
                        }
                    }
                    painter.rect_stroke(
                        board,
                        4.0,
                        Stroke::new(1.0_f32, Color32::from_rgb(76, 91, 112)),
                        egui::StrokeKind::Inside,
                    );
                });
        });

        if self.running {
            ctx.request_repaint_after(Duration::from_millis(8));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blinker_oscillates_between_horizontal_and_vertical() {
        let mut app = LifeApp::default();
        let centre_x = GRID_WIDTH / 2;
        let centre_y = GRID_HEIGHT / 2;
        for x in centre_x - 1..=centre_x + 1 {
            app.set_alive(centre_y * GRID_WIDTH + x, true);
        }

        app.step();
        assert!(app.world.is_alive((centre_y - 1) * GRID_WIDTH + centre_x));
        assert!(app.world.is_alive(centre_y * GRID_WIDTH + centre_x));
        assert!(app.world.is_alive((centre_y + 1) * GRID_WIDTH + centre_x));
        assert_eq!(
            app.world
                .cells
                .iter()
                .filter(|&&cell| cell & CELL_CONWAY_FLAG != 0)
                .count(),
            3
        );

        app.step();
        for x in centre_x - 1..=centre_x + 1 {
            assert!(app.world.is_alive(centre_y * GRID_WIDTH + x));
        }
        assert_eq!(
            app.world
                .cells
                .iter()
                .filter(|&&cell| cell & CELL_CONWAY_FLAG != 0)
                .count(),
            3
        );
    }

    #[test]
    fn conway_neighbours_wrap_across_board_edges() {
        let mut world = World::new();
        let y = GRID_HEIGHT / 2;
        for x in [GRID_WIDTH - 1, 0, 1] {
            world.set_conway_alive(y * GRID_WIDTH + x, true);
        }

        world.step_conway(true);

        assert!(world.is_alive((y - 1) * GRID_WIDTH));
        assert!(world.is_alive(y * GRID_WIDTH));
        assert!(world.is_alive((y + 1) * GRID_WIDTH));
        assert_eq!(
            world
                .cells
                .iter()
                .filter(|&&cell| cell & CELL_CONWAY_FLAG != 0)
                .count(),
            3
        );
    }

    #[test]
    fn parallel_conway_step_matches_sequential_rules() {
        let mut world = World::new();
        for y in 120..190 {
            for x in 180..250 {
                world.set_conway_alive(y * GRID_WIDTH + x, true);
            }
        }

        let previous: Vec<bool> = world
            .cells
            .iter()
            .map(|&cell| cell & CELL_CONWAY_FLAG != 0)
            .collect();
        let mut expected = vec![false; previous.len()];
        for y in 0..GRID_HEIGHT {
            for x in 0..GRID_WIDTH {
                let mut neighbours = 0;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let neighbour_x = x as isize + dx;
                        let neighbour_y = y as isize + dy;
                        if neighbour_x >= 0
                            && neighbour_x < GRID_WIDTH as isize
                            && neighbour_y >= 0
                            && neighbour_y < GRID_HEIGHT as isize
                        {
                            neighbours += usize::from(
                                previous[neighbour_y as usize * GRID_WIDTH + neighbour_x as usize],
                            );
                        }
                    }
                }
                let index = y * GRID_WIDTH + x;
                expected[index] = if previous[index] {
                    matches!(neighbours, 2 | 3)
                } else {
                    neighbours == 3
                };
            }
        }

        world.step_conway(true);

        assert!(world.candidates.len() >= 4_096);
        for (index, expected_alive) in expected.into_iter().enumerate() {
            assert_eq!(world.is_alive(index), expected_alive, "cell {index}");
        }
    }

    #[test]
    fn glider_tool_places_five_cells() {
        let mut app = LifeApp::default();
        app.place_creature(CreatureTool::Pattern(LifePattern::Glider), 10, 10);

        assert_eq!(
            app.world
                .cells
                .iter()
                .filter(|&&cell| cell & CELL_CONWAY_FLAG != 0)
                .count(),
            5
        );
        assert!(app.world.is_alive(10 * GRID_WIDTH + 11));
        assert!(app.world.is_alive(12 * GRID_WIDTH + 12));
    }

    #[test]
    fn pattern_placement_respects_rotation_and_mirroring() {
        let mut app = LifeApp::default();
        app.pattern_rotation = 1;
        app.place_creature(CreatureTool::Pattern(LifePattern::Glider), 10, 10);

        assert!(app.world.is_alive(10 * GRID_WIDTH + 10));
        assert!(app.world.is_alive(11 * GRID_WIDTH + 10));
        assert!(app.world.is_alive(11 * GRID_WIDTH + 12));
        assert_eq!(
            app.world
                .cells
                .iter()
                .filter(|&&cell| cell & CELL_CONWAY_FLAG != 0)
                .count(),
            5
        );

        app.clear();
        app.pattern_rotation = 0;
        app.pattern_mirrored = true;
        app.place_creature(CreatureTool::Pattern(LifePattern::Glider), 10, 10);
        assert!(app.world.is_alive(11 * GRID_WIDTH + 10));
    }

    #[test]
    fn ant_turns_right_on_dead_tile_and_creates_langton_tile() {
        let mut app = LifeApp::default();
        app.world.ants.push(Ant {
            x: GRID_WIDTH - 1,
            y: 0,
            direction: Direction::Up,
            alive: true,
        });

        app.world.step_ants(true);

        assert!(app.world.is_alive(GRID_WIDTH - 1));
        assert_ne!(app.world.cells[GRID_WIDTH - 1] & CELL_LANGTON_FLAG, 0);
        assert_eq!(app.world.cells[GRID_WIDTH - 1] & CELL_CONWAY_FLAG, 0);
        assert_eq!(app.world.ants[0].x, 0);
        assert_eq!(app.world.ants[0].y, 0);
        assert!(matches!(app.world.ants[0].direction, Direction::Right));
    }

    #[test]
    fn ant_treats_conway_live_tile_as_langton_live_and_clears_it() {
        let mut app = LifeApp::default();
        app.place_creature(CreatureTool::Pattern(LifePattern::Glider), 10, 10);
        app.world.ants.push(Ant {
            x: 11,
            y: 10,
            direction: Direction::Up,
            alive: true,
        });

        app.world.step_ants(true);

        assert!(!app.world.is_alive(10 * GRID_WIDTH + 11));
        assert!(matches!(app.world.ants[0].direction, Direction::Left));
    }

    #[test]
    fn ant_starts_in_the_selected_rotation() {
        let mut app = LifeApp::default();
        app.pattern_rotation = 1;
        app.place_creature(CreatureTool::LangtonsAnt, 10, 10);

        assert!(matches!(app.world.ants[0].direction, Direction::Right));
    }

    #[test]
    fn disabling_wrap_uses_dead_edges_and_stops_ants_at_the_boundary() {
        let mut world = World::new();
        let y = GRID_HEIGHT / 2;
        for x in [GRID_WIDTH - 1, 0, 1] {
            world.set_conway_alive(y * GRID_WIDTH + x, true);
        }
        world.step_conway(false);
        assert_eq!(
            world
                .cells
                .iter()
                .filter(|&&cell| cell & CELL_CONWAY_FLAG != 0)
                .count(),
            0
        );

        world.ants.push(Ant {
            x: GRID_WIDTH - 1,
            y: 0,
            direction: Direction::Up,
            alive: true,
        });
        world.step_ants(false);
        assert!(!world.ants[0].alive);
        assert_eq!((world.ants[0].x, world.ants[0].y), (GRID_WIDTH - 1, 0));
    }

    #[test]
    fn creature_menu_patterns_have_expected_live_cell_counts() {
        let patterns = [
            (LifePattern::Block, 4),
            (LifePattern::Beehive, 6),
            (LifePattern::Loaf, 7),
            (LifePattern::Blinker, 3),
            (LifePattern::Toad, 6),
            (LifePattern::Beacon, 8),
            (LifePattern::Pulsar, 48),
            (LifePattern::Glider, 5),
            (LifePattern::LightweightSpaceship, 9),
            (LifePattern::GosperGliderGun, 36),
            (LifePattern::RPentomino, 5),
        ];
        let mut app = LifeApp::default();

        for (pattern, expected_count) in patterns {
            app.clear();
            app.place_creature(CreatureTool::Pattern(pattern), 10, 10);
            let live_count = app
                .world
                .cells
                .iter()
                .filter(|&&cell| cell & CELL_CONWAY_FLAG != 0)
                .count();
            assert_eq!(live_count, expected_count, "{pattern:?}");
        }
    }

    #[test]
    fn langton_tiles_are_immune_and_do_not_count_as_conway_neighbours() {
        let mut world = World::new();
        let target = 20 * GRID_WIDTH + 20;
        world.set_langton_alive((19 * GRID_WIDTH) + 19, true);
        world.set_conway_alive(19 * GRID_WIDTH + 20, true);
        world.set_conway_alive(19 * GRID_WIDTH + 21, true);

        let immune_tile = 40 * GRID_WIDTH + 40;
        world.set_langton_alive(immune_tile, true);
        world.set_conway_alive(39 * GRID_WIDTH + 39, true);
        world.set_conway_alive(39 * GRID_WIDTH + 40, true);
        world.set_conway_alive(39 * GRID_WIDTH + 41, true);

        world.step_conway(true);

        assert_eq!(
            world.cells[target] & (CELL_CONWAY_FLAG | CELL_LANGTON_FLAG),
            0
        );
        assert_ne!(world.cells[immune_tile] & CELL_LANGTON_FLAG, 0);
        assert_eq!(
            world.cells[immune_tile] & CELL_CONWAY_FLAG,
            0,
            "Conway evolution must not convert or remove a Langton tile"
        );
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([900.0, 650.0])
            .with_min_inner_size([480.0, 360.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Cellular Automata Sandbox: Conway vs. Langton",
        options,
        Box::new(|_creation_context| Ok(Box::<LifeApp>::default())),
    )
}
