{
  lib,
  stdenv,
  fetchFromGitHub,
  makeWrapper,
  makeDesktopItem,
  copyDesktopItems,
  pkg-config,
  wayland,
  wayland-scanner,
  python3,
  gst_all_1,
  pipewire,
  openssl,
  kdePackages,
  android-tools,
  libva-utils,
}:

let
  gstPlugins = [
    gst_all_1.gstreamer.out
    gst_all_1.gst-plugins-base
    gst_all_1.gst-plugins-good
    gst_all_1.gst-plugins-bad
    gst_all_1.gst-plugins-ugly
    pipewire
  ];

  runtimePath = lib.makeBinPath [
    gst_all_1.gstreamer
    openssl
    kdePackages.libkscreen
    android-tools
    libva-utils
  ];

  gstPluginPath = lib.makeSearchPath "lib/gstreamer-1.0" gstPlugins;
in
stdenv.mkDerivation rec {
  pname = "tandem";
  version = "0.10.0";

  src = fetchFromGitHub {
    owner = "saharshbaiju";
    repo = "tandem";
    rev = "v${version}";
    hash = "sha256-5UiPCpqPHgh1NKT6MPBJcHaHkDRpbnIbtVDZUudAifY=";
  };

  nativeBuildInputs = [
    pkg-config
    wayland-scanner
    makeWrapper
    copyDesktopItems
  ];

  buildInputs = [
    wayland
  ];

  postPatch = ''
    substituteInPlace linux/backends/kwin_helper.py \
      --replace-fail 'return os.path.join(install_dir(), HELPER_NAME)' "return \"$out/libexec/tandem-kwin-helper\"" \
      --replace-fail 'def is_current():' $'def is_current():\n    return os.access(helper_path(), os.X_OK)\n\ndef _unused_is_current():'
  '';

  buildPhase = ''
    runHook preBuild
    make -C linux/kwin-helper
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall

    install -Dm755 linux/kwin-helper/build/tandem-kwin-helper $out/libexec/tandem-kwin-helper

    mkdir -p $out/share/tandem
    cp -r linux $out/share/tandem/linux
    rm -rf $out/share/tandem/linux/kwin-helper/build
    find $out/share/tandem/linux -name __pycache__ -prune -exec rm -rf {} +
    install -Dm644 LICENSE $out/share/tandem/LICENSE
    install -Dm644 NOTICE $out/share/tandem/NOTICE

    chmod +x $out/share/tandem/linux/tandem $out/share/tandem/linux/start-tandem.sh

    mkdir -p $out/bin
    makeWrapper $out/share/tandem/linux/tandem $out/bin/tandem \
      --set TANDEM_PYTHON "${python3}/bin/python3" \
      --prefix PATH : "${runtimePath}" \
      --prefix GST_PLUGIN_SYSTEM_PATH_1_0 : "${gstPluginPath}"

    makeWrapper $out/share/tandem/linux/start-tandem.sh $out/bin/tandem-daemon \
      --set TANDEM_PYTHON "${python3}/bin/python3" \
      --prefix PATH : "${runtimePath}" \
      --prefix GST_PLUGIN_SYSTEM_PATH_1_0 : "${gstPluginPath}"

    runHook postInstall
  '';

  desktopItems = [
    (makeDesktopItem {
      name = "tandem";
      desktopName = "Tandem";
      comment = "Use an Android phone as a second monitor";
      exec = "tandem";
      icon = "video-display";
      terminal = true;
      categories = [ "Utility" ];
    })
  ];

  meta = with lib; {
    description = "Turn an Android phone or tablet into a low-latency virtual second monitor for Linux";
    homepage = "https://saharshbaiju.github.io/tandem/";
    license = licenses.gpl3Only;
    platforms = platforms.linux;
    mainProgram = "tandem";
  };
}
