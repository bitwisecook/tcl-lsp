import argparse
import json
import random
import resource
import statistics
import subprocess
import tempfile
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument('old_target', type=Path)
parser.add_argument('new_target', type=Path)
parser.add_argument('--samples', type=int, default=7)
parser.add_argument('--runtime', choices=('vm', 'standalone'))
args = parser.parse_args()
old_target = args.old_target.resolve()
new_target = args.new_target.resolve()

with tempfile.TemporaryDirectory(prefix='tcl-source-benchmark-') as root_name:
    root = Path(root_name)
    plans = [('ascii', b'#' + b'a' * 1048572 + b'\n'),
             ('utf8', b'#' + 'é'.encode() * 524286 + b'\n')]
    samples = []
    for case, comment in plans:
        (root / 'data.tcl').write_bytes(comment + b'incr loaded\n')
        (root / 'main.tcl').write_text('set loaded 0\nfor {set i 0} {$i < 20} {incr i} {source data.tcl}\nputs $loaded\n')
        for runtime, relative, flags in [('vm', 'debug/tclvm', []), ('standalone', 'debug/examples/run_script', ['--quiet'])]:
            if args.runtime and runtime != args.runtime:
                continue
            timings = {old_target: [], new_target: []}
            order_generator = random.Random(2330)
            for trial in range(args.samples + 1):
                order = [old_target, new_target]
                order_generator.shuffle(order)
                for target in order:
                    before = resource.getrusage(resource.RUSAGE_CHILDREN)
                    completed = subprocess.run([str(target / relative), *flags, '--tcl-version', '9.0', 'main.tcl'], cwd=root, capture_output=True, check=True)
                    after = resource.getrusage(resource.RUSAGE_CHILDREN)
                    if completed.stdout != b'20\n':
                        raise RuntimeError((runtime, case, target, completed.stdout, completed.stderr))
                    if completed.stderr:
                        raise RuntimeError((runtime, case, target, completed.stderr))
                    if trial:
                        timings[target].append((after.ru_utime - before.ru_utime) + (after.ru_stime - before.ru_stime))
            samples.append({'case': case, 'runtime': runtime, 'loads_per_sample': 20, 'bytes_per_file': (root / 'data.tcl').stat().st_size, 'old_cpu_seconds': timings[old_target], 'new_cpu_seconds': timings[new_target], 'old_median': statistics.median(timings[old_target]), 'new_median': statistics.median(timings[new_target])})
    print(json.dumps(samples, indent=2))
