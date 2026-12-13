{
  description = "Reproducible Rust build with rust-overlay";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay.url = "github:oxalica/rust-overlay";
  };

  outputs = { self, nixpkgs, flake-utils, rust-overlay }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = import nixpkgs {
          inherit system;
          overlays = [ rust-overlay.overlays.default ];
        };

        rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;

        rustPlatform = pkgs.makeRustPlatform {
          cargo = rustToolchain;
          rustc = rustToolchain;
        };

        manifest = (pkgs.lib.importTOML ./Cargo.toml).package;

        package = rustPlatform.buildRustPackage {
          pname = manifest.name;
          version = manifest.version;
          src = pkgs.lib.cleanSource ./.;

          cargoLock.lockFile = ./Cargo.lock;

          nativeBuildInputs = [ pkgs.pkg-config pkgs.installShellFiles ];
          buildInputs = [ pkgs.openssl pkgs.aws-lc ];
          doCheck = true;

          postInstall = ''
            completionDir="$TMPDIR/leetcode-runner-cli-completions"
            mkdir -p "$completionDir"

            for shell in bash elvish fish powershell zsh; do
              "$out/bin/leetcode-runner-cli" completions "$shell" \
                > "$completionDir/$shell"
            done

            installShellCompletion --cmd leetcode-runner-cli \
              --bash "$completionDir/bash" \
              --fish "$completionDir/fish" \
              --powershell "$completionDir/powershell" \
              --zsh "$completionDir/zsh"

            mkdir -p "$out/share/leetcode-runner-cli/completions"
            install -Dm644 "$completionDir/elvish" \
              "$out/share/leetcode-runner-cli/completions/leetcode-runner-cli.elv"
          '';
        };
      in
      {
        packages.default = package;

        checks.cargo-test = package;

        devShells.default = pkgs.mkShell {
          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = [
            rustToolchain
            pkgs.openssl
            pkgs.aws-lc
            pkgs.clippy
            pkgs.rustfmt
          ];

          RUST_SRC_PATH = "${rustToolchain}/lib/rustlib/src/rust/library";
        };
      }
    );
}