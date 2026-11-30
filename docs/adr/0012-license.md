# 0012. License

Status: Accepted
Date: 2026-11-30

## Context

The project will be public on GitHub, so it needs a license. The first version of this record selected `MIT OR Apache-2.0`, which is the Rust convention. The owner asked for MIT or a permissive equivalent.

## Decision

License the project under MIT only. The repository holds one `LICENSE` file. The workspace manifest sets `license = "MIT"`. The copyright holder is Abe Flansburg, and the year is 2026.

## Consequences

- One short license is simple to read, and GitHub can identify it.
- The project does not give the explicit patent grant that Apache-2.0 contains.
