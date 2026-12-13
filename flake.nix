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
      in
      {
        packages.default = rustPlatform.buildRustPackage {
          pname = manifest.name;
          version = manifest.version;
          src = pkgs.lib.cleanSource ./.;

          cargoLock.lockFile = ./Cargo.lock;

          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = [ pkgs.openssl pkgs.aws-lc ];

          postInstall = ''
            completionDir="$TMPDIR/leetcode-runner-cli-completions"
            mkdir -p "$completionDir"

            for shell in bash elvish fish powershell zsh; do
              "$out/bin/leetcode-runner-cli" completions "$shell" \
                > "$completionDir/$shell"
            done

            install -Dm644 "$completionDir/bash" \
              "$out/share/bash-completion/completions/leetcode-runner-cli"
            install -Dm644 "$completionDir/fish" \
              "$out/share/fish/vendor_completions.d/leetcode-runner-cli.fish"
            install -Dm644 "$completionDir/zsh" \
              "$out/share/zsh/site-functions/_leetcode-runner-cli"
            install -Dm644 "$completionDir/elvish" \
              "$out/share/leetcode-runner-cli/completions/elvish"
            install -Dm644 "$completionDir/powershell" \
              "$out/share/leetcode-runner-cli/completions/powershell"
          '';
        };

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