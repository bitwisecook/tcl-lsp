import subprocess, resource, time, os, sys
env = dict(os.environ, LC_ALL="C.UTF-8")
B = {"fixed": "/home/user/rc4/target/debug/tcl", "base": "/home/user/rc3/target/debug/tcl"}
files = ["fixtures/fx_0001.tcl", "/home/user/tcl-lsp/tmp/tcllib-2.0/modules/asn/asn.tcl"]
modes = {"opt": ["opt"], "min": ["minify"], "minc": ["minify", "--compact"]}
out = []
for rep in range(3):
    for b in B:
        for f in files:
            for m, a in modes.items():
                r0 = resource.getrusage(resource.RUSAGE_CHILDREN); t0 = time.time()
                subprocess.run([B[b]] + a + ["--dialect", "tcl8.6", f], capture_output=True, env=env)
                r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
                out.append((b, m, os.path.basename(f), r1.ru_utime - r0.ru_utime + r1.ru_stime - r0.ru_stime, time.time() - t0))
import collections
agg = collections.defaultdict(list)
for b, m, f, c, w in out: agg[(f, m, b)].append((c, w))
for k in sorted(agg):
    v = agg[k]; print(k, "cpu min/med/max %.2f/%.2f/%.2f" % (min(x[0] for x in v), sorted(x[0] for x in v)[1], max(x[0] for x in v)), "wall max %.1f" % max(x[1] for x in v))
