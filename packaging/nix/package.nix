# Glossplay for Nix and NixOS: `nix build`, `nix run`, or the flake's package in a NixOS or
# Home Manager configuration.
{
  lib,
  fetchurl,
  rustPlatform,
  pkg-config,
  makeWrapper,
  zstd,
  sqlite,
  ffmpeg,
  mpv-unwrapped,
  libGL,
  libxkbcommon,
  wayland,
  libx11,
  libxcursor,
  libxi,
  libxrandr,
  libxcb,
}:

let
  root = ../..;
  version = (lib.importTOML (root + "/Cargo.toml")).workspace.package.version;
  # lindera-ipadic (Japanese word splitting) downloads its dictionary while it builds, which
  # the sandbox does not allow. The archive is fetched here instead and put where the build
  # script looks for a cached one. The directory is named after the crate's version, taken
  # from Cargo.lock, and the dictionary format (DICTIONARY_FORMAT_VERSION in
  # lindera-dictionary): when lindera is updated, check that the file name, the hash and
  # the format number below still match its build.rs and sources.
  linderaVersion =
    (lib.findFirst (p: p.name == "lindera-ipadic") null (lib.importTOML (root + "/Cargo.lock")).package)
    .version;
  linderaFormat = "2";
  ipadic = fetchurl {
    url = "https://Lindera.dev/mecab-ipadic-2.7.0-20250920.tar.gz";
    hash = "sha256-p7qfZF/+cJTlauHEqB0QDfj7seKLvheSYi6XKOFi2z0=";
  };
  # Libraries the program loads at run time (dlopen) rather than linking them, so they go
  # on its RUNPATH: mpv's, for playback; EGL, the keyboard, Wayland and X11 (in an X11
  # session) for the window. The RUNPATH is the program's own: the programs it runs do not
  # inherit it.
  runtimeLibs = [
    mpv-unwrapped
    libGL
    libxkbcommon
    wayland
    libx11
    libxcursor
    libxi
    libxrandr
    libxcb
  ];
in
rustPlatform.buildRustPackage {
  pname = "glossplay";
  inherit version;

  src = lib.fileset.toSource {
    inherit root;
    fileset = lib.fileset.unions [
      (root + "/Cargo.toml")
      (root + "/Cargo.lock")
      # Every workspace member: cargo needs them all present.
      (root + "/crates")
      # The window icon is built into the program; the SVG is the menu icon.
      (root + "/assets/icon-256.png")
      (root + "/assets/icon.svg")
      (root + "/packaging/glossplay.desktop")
    ];
  };

  cargoLock.lockFile = root + "/Cargo.lock";
  cargoBuildFlags = [
    "-p"
    "glossplay"
    "--bin"
    "glossplay"
  ];
  # Some tests start mpv, FFmpeg and a window; CI runs them.
  doCheck = false;

  nativeBuildInputs = [
    pkg-config
    makeWrapper
  ];
  # zstd-sys finds its library through pkg-config; rusqlite links the system SQLite.
  buildInputs = [
    zstd
    sqlite
  ];

  preBuild = ''
    export LINDERA_BUILD_DICTIONARY_CACHE_DIR="$TMPDIR/lindera"
    mkdir -p "$LINDERA_BUILD_DICTIONARY_CACHE_DIR/${linderaVersion}-fmt${linderaFormat}"
    cp ${ipadic} \
      "$LINDERA_BUILD_DICTIONARY_CACHE_DIR/${linderaVersion}-fmt${linderaFormat}/mecab-ipadic-2.7.0-20250920.tar.gz"
  '';

  postInstall = ''
    install -Dm644 packaging/glossplay.desktop $out/share/applications/glossplay.desktop
    substituteInPlace $out/share/applications/glossplay.desktop \
      --replace-fail "Exec=glossplay " "Exec=$out/bin/glossplay "
    install -Dm644 assets/icon.svg $out/share/icons/hicolor/scalable/apps/glossplay.svg
    # FFmpeg extracts subtitles and audio from the video; the system's own, if there is
    # one, comes first.
    wrapProgram $out/bin/glossplay --suffix PATH : "${lib.makeBinPath [ ffmpeg ]}"
  '';

  # After the fixup, which shrinks the RUNPATH to the libraries the program links:
  # those it loads at run time are not among them.
  postFixup = ''
    patchelf --add-rpath "${lib.makeLibraryPath runtimeLibs}" $out/bin/.glossplay-wrapped
  '';

  passthru = { inherit runtimeLibs; };

  meta = {
    description = "A video player for language learners: dual subtitles, live transcription, word lookup, Anki, voice-over";
    homepage = "https://github.com/Magerko/glossplay";
    license = lib.licenses.gpl3Plus;
    mainProgram = "glossplay";
    platforms = lib.platforms.linux;
  };
}
