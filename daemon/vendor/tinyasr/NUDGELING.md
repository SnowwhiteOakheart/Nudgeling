# TinyASR

Sources of [TinyASR](https://github.com/dkaraush/tinyasr), revision `82df8aaa266baacd80f54f80459028dd24e55b31` of 2027-01-01,
Apache-2.0 (`LICENSE`). `src/` is unchanged; `Cargo.toml` is shortened.

It lies here because the crate on crates.io is an older one under the GPL, which does not go with our licence, and because the
repository holds 2 GB of models that Cargo would load. To update it: take over `src/` and `LICENSE` of a newer revision, make sure
that it is still Apache-2.0, and fetch the packs in `crates/nudgeling-daemon/src/ear_packs.rs` that belong to it.
