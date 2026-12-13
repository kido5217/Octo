# Octo

Personal data-pipeline orchestrator. See [IDEA.md](IDEA.md) for the architecture.

## Development

Nix flake pinned environment. Enter the dev shell:

```sh
nix develop          # or: direnv allow  (with nix-direnv; optional)
```

Commands run through `just`: `fmt`, `clippy`, `test`, `build`, `run`, `release`, `clean`. Hermetic build: `nix build` → `./result/bin/octo`.
