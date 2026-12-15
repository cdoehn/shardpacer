"""Repository links in the CLI reference may identify files or directories."""
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "validation"))
import check_readme


class ReadmeLinks(unittest.TestCase):
    def test_file_and_directory_links_follow_the_spelling_in_the_guide(self):
        with patch.object(check_readme, "pages", return_value=iter(())):
            check_readme.check(None, "[source](src/) [entry](src/main.rs)")
            for path in ("src/nonexistent/", "src/main.rs/", "src", "src/missing.rs"):
                with self.subTest(path=path), self.assertRaisesRegex(ValueError, "Missing"):
                    check_readme.check(None, f"[entry]({path})")
