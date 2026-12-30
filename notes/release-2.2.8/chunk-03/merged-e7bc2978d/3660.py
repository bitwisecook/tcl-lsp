import subprocess,sys,json,re
B=json.load(open('/tmp/rp/bodies.json'))['3660']; s=re.findall(r"```tcl\n(.*?)```",B,re.S)[0]
s="lappend auto_path tmp/tcllib-2.0/modules\n"+s
def run(p): x=subprocess.run(['tclsh8.6'],input=p,capture_output=True,text=True); return x.stdout,x.stderr[:80]
print('original',run(s))
for b in sys.argv[1:]:
    for m in ('--compact','--aggressive','--isolated'):
        a=[m] if m!='--isolated' else ['--compact',m]
        o=subprocess.run([b,'minify',*a,'-'],input=s,capture_output=True,text=True); print(b,m,run(o.stdout),o.stderr[:80])
