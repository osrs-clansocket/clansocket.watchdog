# clansocket.watchdog

The watchdog of [ClanSocket](https://clansocket.com) asks the relay for its figures every 10 seconds. It keeps 90 days of uptime, incidents and counts, and serves them to the website.

| Folder | Holds |
|---|---|
| `watchdog` | the program in Rust. Its [README](watchdog/README.md) explains the store, the routes and the settings |
| `crates` | two libraries it shares with the project's other programs: safe file writing and program arguments |
| `relay`, `deploy` | the files of the relay and of the server that the tests compare the watchdog with |

## Download

The [releases](https://github.com/osrs-clansocket/clansocket.watchdog/releases) hold the built program for Linux and Windows on x86-64, with the licences of the libraries in it.

## Build

It needs Rust through `rustup`. The program lands in `target/watchdog/watchdog`.

```sh
cargo test --locked --workspace
cargo build --locked --profile watchdog
```

## Privacy

A stored sample holds figures of the whole relay. It names no clan, no player and no account.

## Contribute

[CONTRIBUTING.md](CONTRIBUTING.md) says how to report a bug or propose a change, and [SECURITY.md](SECURITY.md) how to report a weakness in private. The [workspace](https://github.com/osrs-clansocket/clansocket) fetches this repository with the other parts of ClanSocket.

## Licence

BSD-2-Clause, in [LICENSE](LICENSE).
