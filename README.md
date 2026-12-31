# clansocket.watchdog

The watchdog of [ClanSocket](https://clansocket.com) asks the relay for its figures every 10 seconds. It keeps 90 days of uptime, incidents and counts, and serves them to the website.

| Folder | Holds |
|---|---|
| `watchdog` | the program in Rust. Its [README](watchdog/README.md) explains the store, the routes and the settings |
| `crates` | two libraries it shares with the project's other programs: safe file writing and program arguments |
| `relay`, `deploy` | the files of the relay and of the server that the tests compare the watchdog with |

## Build

It needs Rust through `rustup`. The program lands in `target/watchdog/watchdog`.

```sh
cargo test --locked --workspace
cargo build --locked --profile watchdog
```

## Contribute

This repository is a copy, written from the project's own workspace. An accepted change is made there and arrives here with the next copy. Open an issue or a pull request here to propose one.

The repository [clansocket](https://github.com/osrs-clansocket/clansocket) fetches this one together with the other parts of ClanSocket.

## Licence

BSD-2-Clause, in [LICENSE](LICENSE).
