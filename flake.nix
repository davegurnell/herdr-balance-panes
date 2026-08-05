{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs =
    {
      nixpkgs,
      flake-utils,
      ...
    }:
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        pkgs = import nixpkgs { inherit system; };

        herdr-balance-panes = pkgs.rustPlatform.buildRustPackage {
          pname = "herdr-balance-panes";
          version = "0.1.0";
          src = ./.;
          cargoLock.lockFile = ./Cargo.lock;
        };
      in
      {
        packages.default = herdr-balance-panes;
        packages.herdr-balance-panes = herdr-balance-panes;

        checks.default = herdr-balance-panes;

        devShells.default = pkgs.mkShell {
          packages = with pkgs; [
            cargo
            clippy
            rustc
            rustfmt
            shellcheck
            shfmt
          ];
        };
      }
    );
}
