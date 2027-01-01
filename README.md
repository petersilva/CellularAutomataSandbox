# Cellular Automata Sandbox: Conway vs. Langton

A small native Rust app built with `egui`/`eframe`, with a 64\_000 × 40\_000 cell board
(100 times the original number of cells), horizontal and vertical scrolling,
adjustable zoom, and multi-core Conway updates for larger active areas.

## Run

```sh
cargo run
```

![Sample Run](Screenshot_20261231_210420.png)

## Controls

- **Play / Pause** to run or stop the simulation
- **Step** to advance one generation
- Set the wide logarithmic speed control from 1 to 100,000 generations per second
- **Randomise** to seed the board
- **Clear** to empty the board
- **Fit board** or the zoom controls to change the view; `Ctrl` + mouse wheel
  zooms at the pointer
- Click cells to toggle them, or click and drag to paint living cells
- Rotate Life patterns by 90° increments, flip them horizontally, or set a
  Langton Ant's starting direction with the rotation control
- **Wrap at edges** toggles wraparound for both Conway and Langton's Ant
- Use the creature palette on the right to place still lifes, oscillators,
  spaceships, the Gosper glider gun, the R-pentomino, or Langton's Ant
- Keyboard shortcuts: `Space` play/pause, `N` step, `R` randomise, `C` clear

Conway live tiles evolve and count as neighbours; Langton live tiles are
immune to Conway evolution and do not count as neighbours. Ants treat either
kind of live tile as live, turning left and clearing it; on a dead tile they
turn right and create a Langton live tile. Langton tiles use a contrasting
colour. With **Wrap at edges** enabled, both Conway and Langton's Ant wrap
around the board; when disabled, Conway treats beyond-edge cells as dead and
ants stop at the edge.
