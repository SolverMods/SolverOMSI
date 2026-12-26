<p align="center"><img alt="SolverOMSI" src="assets/logos/solveromsi.svg" width="220"></p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logos/solveromsi-wordmark-light.svg">
    <img alt="SolverOMSI" src="assets/logos/solveromsi-wordmark-dark.svg" width="420">
  </picture>
</p>

**SolverOMSI** is an independent bus simulator with a *Murder Drones* theme. It plays the maps, buses
and mods of your own copy of **OMSI 2** (the game itself is not included).

## What is different

- **Play as J or V** (Esc → Options → Gameplay → Character), at the wheel and on foot: their own gait,
  faces on the visor, moving hair and tail, and a camera that orbits the figure. In multiplayer the
  other player sees the figure you chose if they have SolverOMSI too.
- **Its own look**: a black and yellow launcher, game menu and loading screen with the Absolute
  Solver's sign.
- **Its own Discord status**: the SolverOMSI logo, and a small picture that tells whether you are on
  time, late, early, paused or taking photos.
- **Its own updates**: the program looks for new versions in this repository only.

The models of J and V are not in this repository. The game reads them from `Humans/J_MurderDrones`,
`Humans/J_MurderDrones_Cat` (J in a fur-collared jacket with cat's ears) and `Humans/Drone`; without them
it shows the map's usual driver.

Any other figure can be added the same way: give its folder under `Humans` a text file
`player_figure.txt` (UTF-8) whose first line is its name, and it is a choice of the menu too. A second
line names the `.hum` when the folder holds several. The other players see it if they have the same
folder.

## Building

The same as openOMSI, see [docs/BUILDING.md](docs/BUILDING.md). On Windows:

```bat
scripts\build-windows.cmd
```

`python scripts/make-icons.py` draws the icons, the logo and the loading screen's artwork from the files
in `assets/logos`.

## Origin and licence

SolverOMSI is an independent project. It is a modified version of
[openOMSI](https://github.com/openOMSI-org/openOMSI) 0.3.62 (commit `38ae2ea`), changed since December
2026; it is not an official openOMSI release and is not affiliated with or endorsed by openOMSI, the
owners of OMSI 2, or the makers of *Murder Drones*.

- Licence: [AGPL-3.0](LICENSE), the same as openOMSI. Whoever receives the program has the right to its
  source code.
- openOMSI's authors and the libraries used: [CONTRIBUTORS.md](CONTRIBUTORS.md), [NOTICE.md](NOTICE.md).
- The documentation in [`docs/`](docs) comes from openOMSI and describes SolverOMSI as well;
  [the original README](docs/OPENOMSI_README.md).
- The server list, the plugin catalog and the community photos are still openOMSI's services.
- Please report SolverOMSI's bugs here, not to openOMSI.
