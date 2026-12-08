import argparse
import json
from pathlib import Path
import resource
import statistics
import subprocess
import tempfile

parser = argparse.ArgumentParser()
parser.add_argument('baseline', type=Path)
parser.add_argument('candidate', type=Path)
parser.add_argument('--samples', type=int, default=5)
args = parser.parse_args()
products = [args.baseline.resolve(), args.candidate.resolve()]
observations = []
with tempfile.TemporaryDirectory(prefix='tcl-quoted-source-') as folder:
    root = Path(folder)
    entry = b'set specimen "literal caf\xc3\xa9"\n'
    (root / 'main.tcl').write_text('source data.tcl\nputs $specimen\n')
    for size in (2500, 5000, 10000):
        body = entry * size
        (root / 'data.tcl').write_bytes(body)
        samples = [[], []]
        for trial in range(args.samples+1):
            for kind in ((0, 1) if trial % 2 == 0 else (1, 0)):
                before = resource.getrusage(resource.RUSAGE_CHILDREN)
                run = subprocess.run([products[kind], '--quiet', '--tcl-version', '9.0', 'main.tcl'], cwd=root, capture_output=True, check=True)
                after = resource.getrusage(resource.RUSAGE_CHILDREN)
                assert run.stdout == b'literal caf\xc3\xa9\n' and not run.stderr, (run.stdout, run.stderr)
                if trial:
                    samples[kind].append(after.ru_utime-before.ru_utime + after.ru_stime-before.ru_stime)
        observations.append({'quoted_words':size, 'bytes':len(body), 'baseline_cpu_seconds':samples[0], 'candidate_cpu_seconds':samples[1], 'baseline_median':statistics.median(samples[0]), 'candidate_median':statistics.median(samples[1])})
print(json.dumps(observations, indent=2))
