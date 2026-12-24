import json,subprocess,sys,os
def run(b,d,f,cwd=None):
    r=subprocess.run([b,'diag','--json','--dialect',d,f],capture_output=True,text=True,cwd=cwd)
    try: j=json.loads(r.stdout)
    except Exception: return ['ERR '+r.stderr[:200]]
    return [f"{x['code']}@{x['line']}:{x['column']}" for x in j[0]['diagnostics']]
fs=sys.argv[1:]
for f in fs:
    for d in ('tcl8.6','tcl9.0'):
        a,b=[run(f'/home/user/{w}/target/debug/tcl',d,f) for w in('replay-base','replay')]
        print(f'{f} {d}\n   before {a}\n   after  {b}')
