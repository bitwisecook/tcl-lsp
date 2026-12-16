import resource
import statistics
import subprocess
import sys
from pathlib import Path

baseline, candidate = [Path(p).resolve() for p in sys.argv[1:3]]
for version in ('tcl8.6', 'tcl9.0', 'tcl9.1'):
    for mode, control in [('ordinary', 'guarded=30 beginCatch=0'), ('inline', 'guarded=0 beginCatch=90')]:
        changes = []
        for pair in range(5):
            runs = {}
            order = [('baseline', baseline), ('candidate', candidate)]
            if pair % 2:
                order.reverse()
            for name, binary in order:
                before = resource.getrusage(resource.RUSAGE_CHILDREN)
                result = subprocess.run([binary, mode, version], check=True, capture_output=True, text=True)
                after = resource.getrusage(resource.RUSAGE_CHILDREN)
                assert not result.stderr and control in result.stdout, result
                cpu = after.ru_utime - before.ru_utime + after.ru_stime - before.ru_stime
                runs[name] = cpu
                print(f'pair={pair+1} {name} cpu_ms={cpu*1000:.3f} {result.stdout.strip()}', flush=True)
            changes.append((runs['candidate'] / runs['baseline'] - 1) * 100)
        print(f'{version} {mode} paired_cpu_change_pct median={statistics.median(changes):+.2f} min={min(changes):+.2f} max={max(changes):+.2f}', flush=True)
