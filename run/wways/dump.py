"""SEED=1 N=60 [EV=1] python3 dump.py gen2|gen KEY: print the program without the class block"""
import sys,importlib
m=sys.argv[1];sys.argv[1:2]=[];k=sys.argv.pop(1);g=importlib.import_module(m)
for f,t in g.L.P[k][0].items():
    print('---',f);[print(f'{i:3} {l}') for i,l in enumerate(t.split('\n'),1)]
