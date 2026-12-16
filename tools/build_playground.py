"""Rebuild the static playground from the native bridge and checked examples."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
HOST = ROOT / 'examples/native_browser_host'
OUTPUT = ROOT / 'docs/playground'


def build(check):
    files = {}
    for name in ('preview.mjs', 'worker.mjs'):
        files[name] = (HOST / name).read_bytes()
    examples = {}
    for key, folder, original, draft, facts, request in [
        ('delivery', 'native_delivery', 'rules.gwt', 'revised.gwt', 'input.json', 'quote delivery'),
        ('refunds', 'native_commerce', 'baseline.gwt', 'candidate.gwt', 'day45.json', 'assess return'),
        ('pricing', 'native_return_values', 'rules.gwt', 'volume.gwt', 'volume-input.json', 'quote order'),
    ]:
        path = ROOT / 'examples' / folder
        examples[key] = dict(original=(path / original).read_text(), draft=(path / draft).read_text(),
                             input=(path / facts).read_text().strip(), request=request)
    examples['pricing']['domain'] = json.loads((ROOT / 'examples/policy_domains/pricing.json').read_text())
    files['examples.json'] = (json.dumps(examples, indent=2) + '\n').encode()
    with tempfile.TemporaryDirectory() as temp:
        out = Path(temp) / 'build'
        subprocess.run([sys.executable, HOST / 'build.py', '--core', ROOT / 'crates/gwt-core',
                        '--output', out, '--toolchain', '1.96.0'], check=True)
        files['engine.wasm'] = (out / 'gwt_browser_preview.wasm').read_bytes()
    if check:
        for name, data in files.items():
            if (OUTPUT / name).read_bytes() != data:
                raise SystemExit(f'Stale {name}. Run python tools/build_playground.py')
    else:
        OUTPUT.mkdir(exist_ok=True)
        for name, data in files.items():
            (OUTPUT / name).write_bytes(data)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    build(parser.parse_args().check)
