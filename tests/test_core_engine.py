"""Tests for DiskAnalyzerCore engine logic."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent))

from disk_analyzer_core import DiskAnalyzerCore, KB, MB, GB, limpiezas_rapidas, volumenes_montados


class TestParseDockerSize:
    def setup_method(self):
        self.core = DiskAnalyzerCore(".")

    def test_no_space_gb(self):
        assert self.core.parse_docker_size("1.5GB") == int(1.5 * GB)

    def test_no_space_mb(self):
        assert self.core.parse_docker_size("500MB") == 500 * MB

    def test_lowercase_kb(self):
        # docker emits kB with lowercase k
        assert self.core.parse_docker_size("2.796kB") == int(2.796 * KB)

    def test_with_space(self):
        assert self.core.parse_docker_size("1.5 GB") == int(1.5 * GB)

    def test_zero_bytes(self):
        assert self.core.parse_docker_size("0B") == 0

    def test_with_percentage_suffix(self):
        assert self.core.parse_docker_size("1.5GB (45%)") == int(1.5 * GB)

    def test_garbage_returns_zero(self):
        assert self.core.parse_docker_size("N/A") == 0


class TestRecommendationLabels:
    """generate_recommendations must filter on the labels categorize_cache
    actually produces ('VS Code Cache' / 'NPM Cache'), not the CLI's
    separate labels ('VS Code' / 'Node.js/npm'). Otherwise these tier-1
    recommendations can never fire for web/GUI users.
    """

    def setup_method(self):
        self.core = DiskAnalyzerCore(".")

    def test_vscode_and_npm_recommendations_fire(self):
        # Labels exactly as categorize_cache produces them. Paths also match
        # the real cache locations these rules scope to (Task 4 of the final
        # review pass: logs/vscode/npm/papelera filter by path as well as
        # `type`, not just `type` alone) -- an arbitrary '/fake/...' path
        # wouldn't fire either rule any more.
        self.core.cache_locations = [
            {"path": str(Path.home() / "Library/Application Support/Code/Cache"), "size": 2 * GB, "type": "VS Code Cache"},
            {"path": "/fake/.npm", "size": 3 * GB, "type": "NPM Cache"},
        ]
        recs = self.core.generate_recommendations()
        # generate_recommendations does not define a separate machine-readable
        # identifier for these tier-1 entries; the 'type' key holds the
        # human-readable label used for display. Assert on that real key.
        types = {r.get("type") for r in recs}
        assert "Cache de VS Code" in types, f"missing vscode rec, got {types}"
        assert "Cache de npm" in types, f"missing npm rec, got {types}"

    def test_categorize_cache_labels_are_covered(self):
        # Guard: every label that generate_recommendations filters on
        # must be producible by categorize_cache.
        assert self.core.categorize_cache(Path("/Users/x/Library/Caches/Code")) == "VS Code Cache"
        assert self.core.categorize_cache(Path("/Users/x/.npm")) == "NPM Cache"


class TestVolumenes:
    def test_solo_puntos_de_montaje_y_sin_enlaces(self, tmp_path, monkeypatch):
        (tmp_path / "USB").mkdir()
        (tmp_path / "Restos").mkdir()
        (tmp_path / "Macintosh HD").symlink_to("/")
        montados = {str(tmp_path / "USB")}
        monkeypatch.setattr("os.path.ismount", lambda r: r in montados or r == "/")
        assert volumenes_montados(str(tmp_path)) == ["/", str(tmp_path / "USB")]

    def test_sin_carpeta_de_volumenes_queda_la_raiz(self, tmp_path):
        assert volumenes_montados(str(tmp_path / "no-existe")) == ["/"]

    def test_get_all_drives_incluye_la_raiz(self):
        drives = DiskAnalyzerCore(".").get_all_drives()
        if DiskAnalyzerCore(".").is_windows:
            return
        assert drives[0]["path"] == "/"
        assert all(d["total"] >= d["free"] for d in drives)

    def test_la_limpieza_rapida_no_toca_otros_volumenes(self):
        """Caches found on an external disk never become a menu cleanup."""
        core = DiskAnalyzerCore(".")
        core.cache_locations = [
            {"path": "/Volumes/USB/Library/Caches/x", "size": 2 * GB, "type": "Cache de Aplicaciones"},
            {"path": "/Volumes/USB/.npm", "size": 3 * GB, "type": "NPM Cache"},
            {"path": "/Volumes/USB/Library/Application Support/Code/Cache", "size": 2 * GB, "type": "VS Code Cache"},
            {"path": "/Volumes/USB/.Trash", "size": 2 * GB, "type": "Papelera"},
        ]
        reglas = limpiezas_rapidas(core.generate_recommendations())
        assert not [r for r in reglas if "/Volumes/" in r["command"]], reglas
