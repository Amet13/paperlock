# paperlock in Blood (pilot)

A port of paperlock, and of the parts of pipeline-core it uses, to [Blood](https://blood-lang.org)
0.0.26. It is an experiment. Releases are still built from the Rust code in `src/`.

## Build and compare

Needs Blood 0.0.26 and Clang 16 or newer.

```sh
cargo build --release --locked
cd blood
blood build paperlock.main -o ../target/paperlock-blood
cd ..
python3 blood/compare/compare.py target/release/paperlock target/paperlock-blood
python3 blood/compare/fuzz.py target/release/paperlock target/paperlock-blood 1500
```

`compare.py` runs both builds on the same small projects and requires the same exit code,
output and files. `fuzz.py` does the same on random papers.

## Known differences

- A broken `.toml`, `.json` or `.csv` file is reported with Blood's parser wording.
- `bind` lowercases key names one letter at a time, so a Greek final sigma or a Turkish `İ`
  in a results key gives a slightly different key.
- Help texts and usage errors are copied from the Rust build's output, not generated.

## Not covered by the pilot

- Only Linux x86-64 has been run. Blood has no Intel macOS host and its Windows build is
  experimental.
- No Blood upgrade has been absorbed yet.
- There is no CI job, release build, fuzz target or dependency audit for this code.
