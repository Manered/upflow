{
  description = "Upflow video converter for x86-64 Linux";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { nixpkgs, ... }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      inherit (pkgs) lib;
      version = (lib.importJSON ./package.json).version;

      source =
        paths:
        lib.fileset.toSource {
          root = ./.;
          fileset = lib.fileset.unions paths;
        };

      documentation = source [
        ./README.md
        ./LICENSE
        ./docs
        ./licenses/MEDIA-TOOLS.md
        ./shell/icons/icon.png
      ];

      frontend = pkgs.buildNpmPackage {
        pname = "upflow-ui";
        inherit version;
        src = source [
          ./package.json
          ./package-lock.json
          ./index.html
          ./tsconfig.json
          ./vite.config.ts
          ./ui
        ];
        npmDeps = pkgs.importNpmLock { npmRoot = ./.; };
        npmConfigHook = pkgs.importNpmLock.npmConfigHook;
        installPhase = "cp -r dist $out";
      };

      # This variant provides x264, AMF, VA-API and NVENC/NVDEC. Nixpkgs
      # sets the driver runpath on libavcodec and libavutil for dlopen.
      ffmpeg = pkgs.ffmpeg_7-full.bin;
      mediaTools =
        pkgs.runCommand "upflow-media-tools"
          {
            nativeBuildInputs = [ pkgs.makeWrapper ];
          }
          ''
            mkdir -p "$out/bin"
            for tool in ffmpeg ffprobe; do
              # Driver libraries may load additional helpers at runtime.
              makeWrapper ${ffmpeg}/bin/$tool "$out/bin/$tool" \
                --suffix LD_LIBRARY_PATH : /run/opengl-driver/lib
            done

            encoders=$("$out/bin/ffmpeg" -hide_banner -encoders)
            for encoder in libx264 h264_nvenc h264_amf h264_vaapi; do
              grep -qw "$encoder" <<< "$encoders"
            done
            accelerators=$("$out/bin/ffmpeg" -hide_banner -hwaccels)
            for accelerator in cuda vaapi; do
              grep -qx "$accelerator" <<< "$accelerators"
            done
          '';

      rust = {
        inherit version;
        src = source [
          ./Cargo.toml
          ./Cargo.lock
          ./engine
          ./shell/Cargo.toml
          ./shell/build.rs
          ./shell/tauri.conf.json
          ./shell/src
          ./shell/capabilities
          ./shell/icons
        ];
        cargoLock.lockFile = ./Cargo.lock;
      };

      # Compile the integration test in the sandbox, then run it on the host
      # so it can use the same video devices and drivers as the desktop app.
      gpuTest = pkgs.rustPlatform.buildRustPackage (
        rust
        // {
          pname = "upflow-gpu-test";
          nativeBuildInputs = [ pkgs.jq ];
          doCheck = false;
          buildPhase = ''
            runHook preBuild
            cargo test --offline --locked --no-run -p upflow-engine --test transcode \
              --message-format=json | jq -r 'select(.target.name=="transcode" and .executable != null) | .executable' > test-path
            runHook postBuild
          '';
          installPhase = ''
            install -Dm755 "$(cat test-path)" "$out/bin/upflow-gpu-test"
          '';
        }
      );
      gpuCheck = pkgs.writeShellScript "upflow-gpu-check" ''
        if [ "$#" -ne 2 ]; then
          echo "Usage: nix run .#gpu-check -- <encoder> <decoder> (e.g. h264_nvenc cuda)" >&2
          exit 2
        fi
        export UPFLOW_TEST_ENCODER="$1" UPFLOW_TEST_DECODER="$2"
        export UPFLOW_TEST_FFMPEG=${mediaTools}/bin/ffmpeg
        export UPFLOW_TEST_FFPROBE=${mediaTools}/bin/ffprobe
        exec ${gpuTest}/bin/upflow-gpu-test --ignored --exact linux_acceleration_switches
      '';

      desktop = {
        pname = "upflow";
        inherit version;
        desktopItems = [
          (pkgs.makeDesktopItem {
            name = "upflow";
            desktopName = "Upflow";
            exec = "upflow";
            icon = "upflow";
            categories = [
              "AudioVideo"
              "Video"
            ];
          })
        ];
        postInstall = ''
          # Keep the tools next to current_exe() without putting a second
          # ffmpeg on the user's PATH when installing Upflow into a profile.
          mkdir -p "$out/libexec/upflow"
          mv "$out/bin/upflow" "$out/libexec/upflow/"
          ln -s ${mediaTools}/bin/{ffmpeg,ffprobe} "$out/libexec/upflow/"
          install -Dm644 shell/icons/icon.png "$out/share/icons/hicolor/256x256/apps/upflow.png"
          mkdir -p "$out/share/doc"
          cp -r ${documentation} "$out/share/doc/upflow"
        '';
        dontWrapGApps = true;
        preFixup = ''
          makeWrapper "$out/libexec/upflow/upflow" "$out/bin/upflow" \
            "''${gappsWrapperArgs[@]}" --suffix PATH : ${lib.makeBinPath [ pkgs.xdg-utils ]}
        '';
        meta = {
          description = "Portable H.264 video converter";
          homepage = "https://github.com/Manered/upflow";
          license = lib.licenses.gpl3Only;
          mainProgram = "upflow";
          platforms = [ system ];
        };
      };

      # Only use the desktop executable from the portable archive. Both builds
      # use the same Nix-provided FFmpeg wrappers and host graphics drivers.
      upflow = pkgs.stdenvNoCC.mkDerivation (
        desktop
        // {
          src = pkgs.fetchurl {
            url = "https://github.com/Manered/upflow/releases/download/v${version}/Upflow-${version}-linux-x64-portable.tar.gz";
            hash = "sha256-WrHKiVl5bRrJZEA+21qEIUOh8fulkNv1qb6DH2C23xk=";
          };
          nativeBuildInputs = with pkgs; [
            autoPatchelfHook
            wrapGAppsHook3
            copyDesktopItems
          ];
          buildInputs = with pkgs; [
            gtk3
            webkitgtk_4_1
            libsoup_3
            glib-networking
            glib
            gdk-pixbuf
            cairo
            dbus
            stdenv.cc.cc.lib
          ];
          installPhase = ''
            runHook preInstall
            install -Dm755 upflow "$out/bin/upflow"
            runHook postInstall
          '';
        }
      );

      fromSource = pkgs.rustPlatform.buildRustPackage (
        rust
        // desktop
        // {
          nativeBuildInputs = with pkgs; [
            pkg-config
            wrapGAppsHook3
            copyDesktopItems
          ];
          buildInputs = with pkgs; [
            aws-lc
            gtk3
            webkitgtk_4_1
            libsoup_3
            glib-networking
          ];
          preBuild = "cp -r ${frontend} dist";
          buildFeatures = [ "upflow/custom-protocol" ];
          cargoBuildFlags = [
            "-p"
            "upflow"
          ];
          cargoTestFlags = [
            "-p"
            "upflow-engine"
          ];
          checkFeatures = [ ];
        }
      );
    in
    {
      packages.${system} = {
        default = upflow;
        inherit upflow;
        source = fromSource;
      };
      apps.${system} = {
        default = {
          type = "app";
          program = "${upflow}/bin/upflow";
          meta.description = upflow.meta.description;
        };
        gpu-check = {
          type = "app";
          program = "${gpuCheck}";
          meta.description = "Check GPU encoding and decoding with the host drivers";
        };
      };
      checks.${system} = {
        inherit upflow;
        source = fromSource;
        transcode =
          pkgs.runCommand "upflow-transcode-check"
            {
              nativeBuildInputs = [ mediaTools ];
            }
            ''
              ${gpuTest}/bin/upflow-gpu-test --ignored --exact \
                inputs_progress_collision_and_errors \
                exports_full_range_h264_at_240_fps \
                normalizes_audio_and_keeps_silent_videos_silent \
                recognizes_patched_files_and_prevents_double_patching \
                downmixes_surround_and_passes_custom_bitrate_to_both_passes
              touch "$out"
            '';
      };
    };
}
