"""Validate the SpecRoad model against the files in this checkout."""
import argparse
from pathlib import Path

from specroad.authoring.code_qualification import project_code_services
from specroad.cli import main
from specroad.cli.invocation_context import InvocationContextBuilder


def validate():
    root = Path(__file__).resolve().parents[2]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--format", choices=("pretty", "json", "sarif"), default="pretty")
    options = parser.parse_args()
    context = InvocationContextBuilder(restore_services=project_code_services(root, None))
    return main(
        ["validate", "--project", str(root / "specroad"), "--strict", "--jobs", "6",
         "--format", options.format],
        context_builder=context,
    )


if __name__ == "__main__":
    raise SystemExit(validate())
