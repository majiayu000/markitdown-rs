"""Run the real benchmark driver with local stand-ins, stopping before timing."""

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path


class BenchmarkComparison(unittest.TestCase):
    def run_driver(self, python_cli, rust_cli, cmp=None):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            driver = root / "scripts/bench.sh"
            driver.parent.mkdir()
            shutil.copyfile(Path(__file__).with_name("bench.sh"), driver)

            def stub(name, body):
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text("#!/bin/sh\n" + body + "\n")
                path.chmod(0o755)

            for name in ("bin/uv", "bin/cargo", "bin/uptime", "oracle/.venv/bin/python"):
                stub(name, "exit 0")
            stub("bin/uname", "echo Darwin")
            stub("bin/sysctl", "echo fixture")
            if cmp is not None:
                stub("bin/cmp", cmp)
            stub("oracle/.venv/bin/markitdown", python_cli)
            stub("target/release/markitdown", rust_cli)
            stub("target/release/examples/bench", "exit 73")
            scratch = root / "scratch"
            scratch.mkdir()
            env = {"PATH": f"{root}/bin:{os.defpath}", "TMPDIR": str(scratch)}
            result = subprocess.run(["bash", "scripts/bench.sh", "1"], cwd=root,
                                    env=env, capture_output=True, text=True, timeout=10)
            self.assertEqual(list(scratch.iterdir()), [])
            return result

    def test_matching_partial_outputs_do_not_hide_failure(self):
        for py, rs in [("exit 1", "exit 1"), ("echo x; exit 1", "echo x"),
                       ("echo x", "echo x; exit 1")]:
            with self.subTest(py=py, rs=rs):
                run = self.run_driver(py, rs)
                self.assertNotIn("same  ", run.stdout)
                self.assertNotIn("DIFF  ", run.stdout)
                self.assertNotIn("## in-process", run.stdout)
                self.assertNotEqual(run.returncode, 0)
                self.assertIn("failed on tests/fixtures/docx/markitdown-test.docx", run.stderr)

    def test_comparison_error_is_not_a_difference(self):
        run = self.run_driver("echo x", "echo y", cmp="exit 2")
        self.assertNotIn("DIFF  ", run.stdout)
        self.assertNotIn("## in-process", run.stdout)
        self.assertNotEqual(run.returncode, 0)
        self.assertIn("failed on tests/fixtures/docx/markitdown-test.docx", run.stderr)

    def test_successful_conversions_keep_byte_comparison_and_continue(self):
        for rs, label in [("echo x", "same"), ("printf x", "DIFF")]:
            with self.subTest(rs=rs):
                run = self.run_driver("echo x", rs)
                self.assertEqual(run.returncode, 73, run.stderr)
                self.assertIn(f"{label}  tests/fixtures/docx/markitdown-test.docx", run.stdout)
                self.assertIn("## in-process", run.stdout)


if __name__ == "__main__":
    unittest.main()
