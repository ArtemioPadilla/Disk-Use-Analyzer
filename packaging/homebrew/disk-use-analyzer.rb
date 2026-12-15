# Cask for the menu-bar app (R4). It lives in a tap of its own,
# ArtemioPadilla/homebrew-tap, as Casks/disk-use-analyzer.rb: this file is
# the template. `desktop/tools/generar-cask.sh vX.Y.Z` fills in the version
# and both sha256 from the release zips and leaves the result in
# `desktop/dist/disk-use-analyzer.rb`, ready to copy into the tap.
# Steps: docs/runbooks/app-bandeja.md, "Homebrew".
cask "disk-use-analyzer" do
  version "REEMPLAZAR_VERSION"

  on_arm do
    sha256 "REEMPLAZAR_SHA256_ARM64"

    url "https://github.com/ArtemioPadilla/Disk-Use-Analyzer/releases/download/v#{version}/DiskUseAnalyzer-v#{version}-macos-arm64.zip"
  end
  on_intel do
    sha256 "REEMPLAZAR_SHA256_X86_64"

    url "https://github.com/ArtemioPadilla/Disk-Use-Analyzer/releases/download/v#{version}/DiskUseAnalyzer-v#{version}-macos-x86_64.zip"
  end

  name "Disk Use Analyzer"
  desc "Disk usage ring in the menu bar, with cleanup and a full analyzer"
  homepage "https://github.com/ArtemioPadilla/Disk-Use-Analyzer"

  livecheck do
    url :url
    strategy :github_latest
  end

  # The app updates itself (R2), so `brew upgrade` leaves it alone unless
  # asked with --greedy.
  auto_updates true
  # Apple Silicon's first macOS; nothing older has been tried.
  depends_on macos: ">= :big_sur"

  app "Disk Use Analyzer.app"

  # Launch at login is a LaunchAgent the app writes on its first run.
  uninstall quit:      "dev.diskanalyzer.app",
            launchctl: "Disk Use Analyzer"

  # ~/.disk-analyzer is left alone: the CLI and the web analyzer keep their
  # results there too.
  zap trash: [
    "~/Library/Application Support/dev.diskanalyzer.app",
    "~/Library/Caches/dev.diskanalyzer.app",
    "~/Library/LaunchAgents/Disk Use Analyzer.plist",
    "~/Library/Preferences/dev.diskanalyzer.app.plist",
    "~/Library/Saved Application State/dev.diskanalyzer.app.savedState",
  ]

  caveats <<~EOS
    Disk Use Analyzer no está notarizada por Apple. La primera vez, ábrela con
    clic derecho sobre la app en /Applications → Abrir → Abrir. Después abre
    con normalidad.

    Para ver todo el disco necesita el Acceso total al disco:
      Ajustes del Sistema → Privacidad y seguridad → Acceso total al disco
    Tras concederlo, cierra la app y vuelve a abrirla.
  EOS
end
