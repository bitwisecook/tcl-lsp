import json,os
D=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
def ld(p): return {os.path.basename(e['file'])[:-4]:[(d['code'],d['line'],d['column']) for d in e['diagnostics'] if d['code'].startswith('W23')] for e in json.load(open(p))}
A=ld(f'{D}/raw/p5_rc_8.6.json');B=ld(f'{D}/raw/p5_rc5_8.6.json')
O={l.split(' ',1)[0]:l.split(' ',1)[1].strip() for l in open(f'{D}/raw/p5_oracle_8.6.txt')}
for n in sorted(A):
    src=open(f'{D}/fixtures/p5/{n}.tcl').read().split('\n')[2]
    truth='OOB' if 'EV=W23' in O[n] else 'ok '
    flag=''
    if (truth=='ok ' and B[n]) : flag='  <-- FP fixed'
    if (truth=='OOB' and not B[n]): flag='  <-- FN fixed'
    print(f'{n} {truth} base={A[n]} fixed={B[n]}  | {src}{flag}')
