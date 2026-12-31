import sys,pathlib,importlib
m=importlib.import_module(sys.argv[1]); import renlib
for n in sys.argv[2:]:
    d=pathlib.Path('/tmp/oo/d')/n; d.mkdir(parents=True,exist_ok=True)
    for f,t in renlib.P[n][0].items(): (d/f).write_text(t)
