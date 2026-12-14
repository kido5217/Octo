{
  description = "Octo — personal data-pipeline orchestrator";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    flake-parts.url = "github:hercules-ci/flake-parts";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    crane.url = "github:ipetkov/crane";
  };

  outputs = inputs@{ flake-parts, ... }:
    flake-parts.lib.mkFlake { inherit inputs; } {
      systems = [ "x86_64-linux" ];

      # `pkgs` shadowed here so everything in this perSystem module sees the
      # rust-overlay-instantiated package set (crane docs' custom-toolchain pattern).
      # `inputs` comes from the outputs lambda; perSystem modules receive `inputs'`, not `inputs`.
      perSystem = { system, ... }:
        let
          pkgs = import inputs.nixpkgs {
            inherit system;
            overlays = [ inputs.rust-overlay.overlays.default ];
          };
          toolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
          craneLib = (inputs.crane.mkLib pkgs).overrideToolchain (_: toolchain);
          octo = craneLib.buildPackage {
            src = pkgs.lib.cleanSourceWith {
              src = pkgs.lib.cleanSource ./.;
              # crane's filterCargoSources (what cleanCargoSource applies) keeps
              # every directory but only .rs/.toml/.lock files — the integration
              # tests additionally need tests/** (fixture *.yaml; CI caught the
              # fixtures missing from the build sandbox).
              filter = path: type:
                builtins.match ".*/tests/.*" path != null
                || craneLib.filterCargoSources path type;
            };
            strictDeps = true;
            doCheck = true;
          };
        in
        {
          packages.octo = octo;
          packages.default = octo;

          devShells.default = craneLib.devShell {
            inputsFrom = [ octo ];
            packages = with pkgs; [
              just
              mold
              cargo-watch
              cargo-nextest
            ];
          };
        };
    };
}
