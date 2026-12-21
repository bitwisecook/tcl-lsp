"""Check both original and rewritten executions against chunk 06's native oracle."""
import argparse
from collections import Counter
import json
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('replay', type=Path)
args = parser.parse_args()

native_path = Path(__file__).with_name('native-chunk06.json')
expected = {}
for row in json.loads(native_path.read_text()):
    slot = {'n': 'scalar', 'a(n)': 'array'}[row['slot']]
    for form in ('variable', 'literal'):
        name = f"{row['case']}-{slot}-{form}.tcl"
        expected[name, row['tcl']] = {
            'direct': row[form]['file'],
            'source': row[form]['source'],
        }

seen = set()
failures = Counter()
for line in args.replay.read_text().splitlines():
    row = json.loads(line)
    key = row['fixture'], row['tcl']
    trial = (*key, row['profile'])
    assert trial not in seen, trial
    seen.add(trial)
    assert row['original'] == expected[key], (trial, row['original'], expected[key])
    if row['rewrite'] != expected[key]:
        failures['all rewrites'] += 1
        if row['matching_or_generic']:
            failures['matching/generic'] += 1
            print(*trial)

profiles = ('tcl', 'tcl8.4', 'tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1')
assert seen == {(*key, profile) for key in expected for profile in profiles}
print(f'Native oracle originals: {len(seen)}/{len(seen)}')
print(f"All rewrites matching native oracle: {len(seen) - failures['all rewrites']}/{len(seen)}")
target_count = len(expected) * 2
print(f"Matching/generic rewrites matching native oracle: {target_count - failures['matching/generic']}/{target_count}")
raise SystemExit(int(bool(failures['matching/generic'])))
